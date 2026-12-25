// The parts of Nozomi that a context-free lexer can't read: indentation, the
// text of a string, a format spec in `#{x:>5}`, and nested block comments.
//
// Indentation follows `crates/nozomi_syntax/src/layout.rs`. That one looks at
// the last word of a line to see whether a deeper line opens a block. Here the
// parser knows: it says so with `valid_symbols[INDENT]`.
//
// The layout tokens are empty and stand right behind the last token of a line,
// so the comments after it are read later, as ordinary comments.

#include "tree_sitter/alloc.h"
#include "tree_sitter/parser.h"

#include <string.h>

enum TokenType {
  NEWLINE,
  INDENT,
  DEDENT,
  // Before a `.method` that starts a line.
  CHAIN_LINE,
  STRING_CONTENT,
  FORMAT_SPEC,
  // The `:` that touches `~name`, which starts no format spec.
  LABEL_COLON,
  // The `<` of `query<Order>`, and not that of `size<limit`.
  TYPE_ARGUMENTS_START,
  // What follows `/*`, with the closing `*/`.
  BLOCK_COMMENT_REST,
  // No rule uses it, so it is only valid while the parser recovers.
  ERROR_SENTINEL,
};

#define MAX_BLOCKS 256

_Static_assert(MAX_BLOCKS * sizeof(uint16_t) <= TREE_SITTER_SERIALIZATION_BUFFER_SIZE, "the blocks must fit");

typedef struct {
  // The column of each open block. The first is the file, at column 0.
  uint16_t columns[MAX_BLOCKS];
  uint32_t count;
} Scanner;

static uint16_t top(const Scanner *scanner) { return scanner->columns[scanner->count - 1]; }

static void reset(Scanner *scanner) {
  scanner->columns[0] = 0;
  scanner->count = 1;
}

static bool is_digit(int32_t c) { return c >= '0' && c <= '9'; }

static bool is_lower(int32_t c) { return c >= 'a' && c <= 'z'; }

static bool is_word(int32_t c) {
  return is_lower(c) || (c >= 'A' && c <= 'Z') || is_digit(c) || c == '_' || c >= 0x80;
}

static bool is_space(int32_t c) { return c == ' ' || c == '\t' || c == '\r' || c == '\n'; }

static void advance(TSLexer *lexer) { lexer->advance(lexer, false); }

// How far the next token is indented, and whether it is on a new line.
typedef struct {
  bool is_new_line;
  bool is_leading;
  uint16_t indent;
} Line;

static void advance_in_line(TSLexer *lexer, Line *line) {
  int32_t c = lexer->lookahead;
  if (c == '\n') {
    *line = (Line){true, true, 0};
  } else if (line->is_leading && (c == ' ' || c == '\t')) {
    if (line->indent < UINT16_MAX) line->indent++;
  } else {
    line->is_leading = false;
  }
  advance(lexer);
}

// Reads the rest of a block comment, whose `/*` is read. False if it never ends.
static bool skip_block_comment(TSLexer *lexer, Line *line) {
  uint32_t depth = 1;
  while (!lexer->eof(lexer)) {
    int32_t c = lexer->lookahead;
    advance_in_line(lexer, line);
    if (c == '/' && lexer->lookahead == '*') {
      depth++;
      advance_in_line(lexer, line);
    } else if (c == '*' && lexer->lookahead == '/') {
      depth--;
      advance_in_line(lexer, line);
      if (depth == 0) return true;
    }
  }
  return false;
}

static bool scan_string_content(TSLexer *lexer) {
  lexer->result_symbol = STRING_CONTENT;
  bool has_content = false;
  while (!lexer->eof(lexer) && lexer->lookahead != '"' && lexer->lookahead != '\\') {
    if (lexer->lookahead == '#') {
      lexer->mark_end(lexer);
      advance(lexer);
      if (lexer->lookahead == '{') return has_content;
    } else {
      advance(lexer);
    }
    has_content = true;
  }
  lexer->mark_end(lexer);
  return has_content;
}

static bool is_in_spec(int32_t c) {
  switch (c) {
    case '<': case '>': case '^': case '.': case '?': case 'x': case 'X':
    case 'b': case 'o': case 'e': case '+': case '#':
      return true;
    default:
      return is_digit(c);
  }
}

// `:>5` when a `}` follows, as `split_spec` in the parser has it.
static bool scan_format_spec(TSLexer *lexer) {
  advance(lexer);
  bool has_spec = false;
  while (is_in_spec(lexer->lookahead)) {
    advance(lexer);
    has_spec = true;
  }
  if (!has_spec || lexer->lookahead != '}') return false;
  lexer->mark_end(lexer);
  lexer->result_symbol = FORMAT_SPEC;
  return true;
}

// Does the `<` here close before anything a type can't hold? In a type a word
// follows another one only after `mut`, `dyn` or a lifetime.
static bool scan_type_arguments_start(TSLexer *lexer) {
  advance(lexer);
  lexer->mark_end(lexer);
  uint32_t level = 1;
  bool is_after_word = false;
  // A limit, so that a long line of `a<a<a<…` is still read fast.
  for (uint32_t read = 0; read < 1000 && !lexer->eof(lexer); read++) {
    int32_t c = lexer->lookahead;
    if (is_word(c) || c == '\'') {
      if (is_after_word || is_digit(c)) return false;
      char word[4] = {0};
      uint32_t length = 0;
      bool is_lifetime = c == '\'';
      do {
        if (length < sizeof(word)) word[length++] = (char)lexer->lookahead;
        advance(lexer);
      } while (is_word(lexer->lookahead));
      is_after_word = !is_lifetime && memcmp(word, "mut", 4) != 0 && memcmp(word, "dyn", 4) != 0;
      continue;
    }
    advance(lexer);
    if (c == ' ') continue;
    is_after_word = false;
    if (c == '&' && lexer->lookahead == '&') return false;
    if (c == '<') {
      level++;
    } else if (c == '>') {
      if (--level == 0) {
        lexer->result_symbol = TYPE_ARGUMENTS_START;
        return true;
      }
    } else if (c == '-') {
      if (lexer->lookahead != '>') return false;
      advance(lexer);
    } else if (!(c == ',' || c == '&' || c == '.' || c == '?' || c == '(' || c == ')' || c == '[' || c == ']')) {
      return false;
    }
  }
  return false;
}

// Words that go on with the statement above, and never start one.
static bool at_continuing_word(TSLexer *lexer) {
  char word[5] = {0};
  uint32_t length = 0;
  while (is_word(lexer->lookahead)) {
    if (length == sizeof(word) - 1 || !is_lower(lexer->lookahead)) return false;
    word[length++] = (char)lexer->lookahead;
    advance(lexer);
  }
  return !strcmp(word, "else") || !strcmp(word, "then") || !strcmp(word, "with") || !strcmp(word, "and") ||
         !strcmp(word, "in");
}

static bool scan_layout(Scanner *scanner, TSLexer *lexer, const bool *valid_symbols) {
  bool is_recovering = valid_symbols[ERROR_SENTINEL];
  Line line = {false, false, 0};
  // A file can start with an indented line.
  if (valid_symbols[INDENT] && !is_recovering && lexer->get_column(lexer) == 0) {
    line = (Line){true, true, 0};
  }
  lexer->mark_end(lexer);

  while (!lexer->eof(lexer)) {
    if (is_space(lexer->lookahead)) {
      advance_in_line(lexer, &line);
    } else if (lexer->lookahead == '/') {
      bool was_new_line = line.is_new_line;
      Line before = line;
      advance_in_line(lexer, &line);
      if (lexer->lookahead == '/') {
        // It belongs to the line it is on.
        if (!was_new_line) return false;
        while (!lexer->eof(lexer) && lexer->lookahead != '\n') advance_in_line(lexer, &line);
      } else if (lexer->lookahead == '*') {
        advance_in_line(lexer, &line);
        if (!skip_block_comment(lexer, &line)) return false;
        if (!line.is_new_line) return false;
      } else {
        // A division. It can go on with the line above, but never starts one.
        line = before;
        break;
      }
    } else {
      break;
    }
  }

  bool is_eof = lexer->eof(lexer);
  int32_t next = is_eof ? 0 : lexer->lookahead;

  if (is_eof) {
    if (!valid_symbols[DEDENT] || (is_recovering && scanner->count == 1)) return false;
    if (scanner->count > 1) scanner->count--;
    lexer->result_symbol = DEDENT;
    return true;
  }

  // The blocks inside a bracket end with it.
  if (next == ')' || next == ']' || next == '}') {
    if (!valid_symbols[DEDENT] || is_recovering || scanner->count == 1) return false;
    scanner->count--;
    lexer->result_symbol = DEDENT;
    return true;
  }

  if (!line.is_new_line) return false;

  if (line.indent > top(scanner) && valid_symbols[INDENT]) {
    if (scanner->count == MAX_BLOCKS) return false;
    scanner->columns[scanner->count++] = line.indent;
    lexer->result_symbol = INDENT;
    return true;
  }

  if (line.indent < top(scanner)) {
    if (valid_symbols[DEDENT]) {
      scanner->count--;
      lexer->result_symbol = DEDENT;
      return true;
    }
    if (!valid_symbols[NEWLINE]) return false;
    // After a mistake a block can be open here that the parser doesn't know.
    while (line.indent < top(scanner)) scanner->count--;
  }

  if (next == '.') {
    advance(lexer);
    // And not `.Variant` or `...`.
    if (is_lower(lexer->lookahead)) {
      if (!valid_symbols[CHAIN_LINE] || is_recovering) return false;
      lexer->result_symbol = CHAIN_LINE;
      return true;
    }
  }

  if (line.indent > top(scanner) || !valid_symbols[NEWLINE]) return false;
  if (next != '.' && at_continuing_word(lexer)) return false;
  lexer->result_symbol = NEWLINE;
  return true;
}

void *tree_sitter_nozomi_external_scanner_create(void) {
  Scanner *scanner = ts_calloc(1, sizeof(Scanner));
  reset(scanner);
  return scanner;
}

void tree_sitter_nozomi_external_scanner_destroy(void *payload) { ts_free(payload); }

unsigned tree_sitter_nozomi_external_scanner_serialize(void *payload, char *buffer) {
  const Scanner *scanner = payload;
  unsigned size = scanner->count * sizeof(uint16_t);
  memcpy(buffer, scanner->columns, size);
  return size;
}

void tree_sitter_nozomi_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
  Scanner *scanner = payload;
  uint32_t count = length / sizeof(uint16_t);
  if (count == 0 || count > MAX_BLOCKS) {
    reset(scanner);
    return;
  }
  memcpy(scanner->columns, buffer, count * sizeof(uint16_t));
  scanner->count = count;
}

bool tree_sitter_nozomi_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
  Scanner *scanner = payload;
  if (!valid_symbols[ERROR_SENTINEL]) {
    if (valid_symbols[STRING_CONTENT]) return scan_string_content(lexer);
    if (valid_symbols[BLOCK_COMMENT_REST]) {
      Line line = {false, false, 0};
      // A comment without an end goes on to the end of the file.
      skip_block_comment(lexer, &line);
      lexer->mark_end(lexer);
      lexer->result_symbol = BLOCK_COMMENT_REST;
      return true;
    }
    if (valid_symbols[LABEL_COLON] && lexer->lookahead == ':') {
      advance(lexer);
      lexer->mark_end(lexer);
      lexer->result_symbol = LABEL_COLON;
      return true;
    }
    if (valid_symbols[FORMAT_SPEC] && lexer->lookahead == ':') return scan_format_spec(lexer);
    if (valid_symbols[TYPE_ARGUMENTS_START] && lexer->lookahead == '<') return scan_type_arguments_start(lexer);
  }
  return scan_layout(scanner, lexer, valid_symbols);
}
