(doc_comment) @annotation

(attribute_item) @annotation

(function_definition
  "let" @context
  name: (_) @name) @item

(val_declaration
  "val" @context
  name: (_) @name) @item

(struct_declaration
  "struct" @context
  name: (_) @name) @item

(field_declaration
  name: (_) @name) @item

(enum_declaration
  "enum" @context
  name: (_) @name) @item

(variant_declaration
  name: (_) @name) @item

(trait_declaration
  "trait" @context
  name: (_) @name) @item

(impl_declaration
  "impl" @context
  trait: (_) @name
  "for" @context
  type: (_) @name) @item

(impl_declaration
  "impl" @context
  .
  type: (_) @name) @item

(type_declaration
  "type" @context
  name: (_) @name) @item

(const_declaration
  "const" @context
  name: (_) @name) @item
