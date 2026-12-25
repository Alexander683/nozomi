// Feeds broken files to the parser: cut off, and with random edits. Each one is
// also read again after an edit, as an editor does. Nothing may crash, read or
// write outside its memory, or take long.
//
//     cc -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -I src \
//       $(pkg-config --cflags --libs tree-sitter) \
//       test/fuzz.c src/scanner.c src/parser.c -o /tmp/fuzz
//     git ls-files '*.nz' '*.nzi' | xargs /tmp/fuzz <seed> <rounds per file>

#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <tree_sitter/api.h>

const TSLanguage *tree_sitter_nozomi(void);

#define MOST_SECONDS 2.0

static uint64_t state;

static uint32_t random_below(uint32_t limit) {
  state ^= state << 13;
  state ^= state >> 7;
  state ^= state << 17;
  return limit == 0 ? 0 : (uint32_t)(state % limit);
}

static const char *const PARTS[] = {
    "\n",   "\n  ", "\n        ", "\t", "\r\n", " ",    "(",    ")",      "[",      "]",       "{",     "}",
    "\"",   "#{",   "\\",         "'",  "/*",   "*/",   "//",   "///",    "=",      "->",      "|",     ".",
    ".x",   "..",   "<",          ">",  "a<b<", ":>5}", "else", "then",   "with",   "in",      "and",   "let f x =",
    "if a", "for",  "match x with", "fun x ->", "select", "0x", "1e",     "\xc3\xa9", "\xff",  "\xe2",  "#!",
};

static double slowest = 0;

static TSTree *parse(TSParser *parser, const TSTree *old, const char *text, uint32_t length, const char *name) {
  clock_t start = clock();
  TSTree *tree = ts_parser_parse_string(parser, old, text, length);
  double seconds = (double)(clock() - start) / CLOCKS_PER_SEC;
  if (seconds > slowest) slowest = seconds;
  if (tree == NULL || seconds > MOST_SECONDS) {
    fprintf(stderr, "%s: %.1f s for this text:\n%.*s\n", name, seconds, (int)length, text);
    exit(1);
  }
  assert(ts_node_end_byte(ts_tree_root_node(tree)) <= length);
  return tree;
}

static TSPoint point_at(const char *text, uint32_t at) {
  TSPoint point = {0, 0};
  for (uint32_t i = 0; i < at; i++) {
    point.column++;
    if (text[i] == '\n') point = (TSPoint){point.row + 1, 0};
  }
  return point;
}

// Replaces `text[start..end]`, and says so in `tree`.
static char *edit(char *text, uint32_t *length, uint32_t start, uint32_t end, const char *part, TSTree *tree) {
  uint32_t added = (uint32_t)strlen(part);
  char *result = malloc(*length - (end - start) + added + 1);
  memcpy(result, text, start);
  memcpy(result + start, part, added);
  memcpy(result + start + added, text + end, *length - end);
  uint32_t new_length = *length - (end - start) + added;
  if (tree != NULL) {
    TSInputEdit input = {start, end, start + added, point_at(text, start), point_at(text, end),
                         point_at(result, start + added)};
    ts_tree_edit(tree, &input);
  }
  free(text);
  *length = new_length;
  return result;
}

int main(int count, char **arguments) {
  if (count < 4) return fprintf(stderr, "usage: fuzz <seed> <rounds> <files…>\n"), 2;
  state = strtoull(arguments[1], NULL, 10) * 2654435761u + 1;
  int rounds = atoi(arguments[2]);
  TSParser *parser = ts_parser_new();
  if (!ts_parser_set_language(parser, tree_sitter_nozomi())) return fprintf(stderr, "wrong ABI version\n"), 1;
  long texts = 0;
  for (int i = 3; i < count; i++) {
    const char *name = arguments[i];
    FILE *file = fopen(name, "rb");
    if (file == NULL) return perror(name), 1;
    fseek(file, 0, SEEK_END);
    uint32_t size = (uint32_t)ftell(file);
    rewind(file);
    char *source = malloc(size + 1);
    size = (uint32_t)fread(source, 1, size, file);
    fclose(file);
    for (int round = 0; round < rounds; round++) {
      uint32_t length = round % 2 == 0 ? size : random_below(size + 1);
      char *text = malloc(length + 1);
      memcpy(text, source, length);
      TSTree *tree = parse(parser, NULL, text, length, name);
      for (uint32_t edits = 1 + random_below(6); edits > 0; edits--) {
        uint32_t start = random_below(length + 1);
        uint32_t end = start + random_below(4) * random_below(8);
        if (end > length) end = length;
        const char *part = PARTS[random_below(sizeof(PARTS) / sizeof(PARTS[0]))];
        text = edit(text, &length, start, end, random_below(4) == 0 ? "" : part, tree);
        TSTree *next = parse(parser, tree, text, length, name);
        ts_tree_delete(tree);
        tree = next;
        texts++;
      }
      ts_tree_delete(tree);
      free(text);
    }
    free(source);
  }
  ts_parser_delete(parser);
  printf("%ld broken texts, the slowest took %.0f ms\n", texts, slowest * 1000);
  return 0;
}
