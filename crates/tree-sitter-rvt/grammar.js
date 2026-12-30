module.exports = grammar({
  name: "rvt",

  extras: ($) => [/\s/, $.line_comment, $.block_comment],

  word: ($) => $.identifier,

  rules: {
    source_file: ($) => repeat($._statement),

    _statement: ($) =>
      choice(
        $.function_definition,
        $.enum_definition,
        $.for_each_statement,
        $.on_statement,
        $.if_statement,
        $.inline_statement,
        $.scoped_block_statement,
        $.declaration_statement,
        $.alias_statement,
        $.expression_statement,
      ),

    function_definition: ($) =>
      seq(
        "function",
        field("name", $.identifier),
        "(",
        optional(commaSep1($.identifier)),
        ")",
        repeat($._statement),
        "end",
      ),

    enum_definition: ($) =>
      seq("enum", field("name", $.identifier), repeat($.enum_value), "end"),

    enum_value: ($) =>
      seq(
        field("name", choice($.identifier, $.boolean)),
        optional(seq("=", field("value", $._expression))),
      ),

    for_each_statement: ($) =>
      seq(
        "for",
        choice(
          seq("each", "player", optional("randomly")),
          seq("each", "object", optional(seq("with", "label", field("label", $._expression)))),
          seq("each", "team"),
        ),
        "do",
        repeat($._statement),
        "end",
      ),

    on_statement: ($) =>
      seq(
        "on",
        field(
          "event",
          choice(
            "pregame",
            "init",
            "local",
            "local init",
            "host migration",
            "double host migration",
            "object death",
            "death",
          ),
        ),
        ":",
        "do",
        repeat($._statement),
        "end",
      ),

    if_statement: ($) =>
      seq(
        "if",
        field("condition", $._expression),
        "then",
        repeat($._statement),
        repeat($.altif_clause),
        optional($.alt_clause),
        "end",
      ),

    altif_clause: ($) =>
      seq("altif", field("condition", $._expression), "then", repeat($._statement)),

    alt_clause: ($) => seq("alt", repeat($._statement)),

    inline_statement: ($) =>
      seq("inline", ":", choice("do", "if", "altif", "alt"), repeat($._statement), "end"),

    scoped_block_statement: ($) => seq("do", repeat($._statement), "end"),

    declaration_statement: ($) =>
      seq(
        "declare",
        field("name", $.declaration_target),
        optional($.network_priority_clause),
        optional(seq("=", field("value", $._expression))),
      ),

    alias_statement: ($) =>
      seq("alias", field("name", $.identifier), "=", field("value", $._expression)),

    expression_statement: ($) => $._expression,

    _expression: ($) =>
      choice(
        $.binary_expression,
        $.unary_expression,
        $.allocate_expression,
        $.call_expression,
        $.member_expression,
        $.subscript_expression,
        $._atom,
      ),

    _atom: ($) =>
      choice(
        $.identifier,
        $.percent,
        $.number,
        $.string,
        $.boolean,
        $.parenthesized_expression,
      ),

    parenthesized_expression: ($) => seq("(", $._expression, ")"),

    declaration_target: ($) =>
      choice($.identifier, $.member_expression, $.subscript_expression),

    network_priority_clause: () =>
      seq("with", "network", "priority", choice("local", "low", "high")),

    unary_expression: ($) => prec.right(9, seq(choice("not", "-", "!"), $._expression)),

    allocate_expression: ($) =>
      seq("allocate", optional("temporary"), field("type", $.allocate_type)),

    allocate_type: ($) =>
      choice(
        "number",
        "object",
        "player",
        "team",
        "timer",
        $.qualified_allocate_type,
      ),

    qualified_allocate_type: ($) =>
      seq(
        field("scope", choice("global", "object", "player", "team")),
        ".",
        field("member_type", choice("number", "object", "player", "team", "timer")),
      ),

    binary_expression: ($) =>
      choice(
        ...[
          ["=", 0],
          ["+=", 0],
          ["-=", 0],
          ["*=", 0],
          ["/=", 0],
          ["%=", 0],
          ["or", 1],
          ["and", 2],
          ["==", 3],
          ["!=", 3],
          ["<", 4],
          [">", 4],
          ["<=", 4],
          [">=", 4],
          ["|", 4],
          ["&", 4],
          ["^", 4],
          ["+", 5],
          ["-", 5],
          ["*", 6],
          ["/", 6],
          ["%", 6],
        ].map(([operator, precedence]) =>
          prec.left(
            precedence,
            seq(field("left", $._expression), field("operator", operator), field("right", $._expression)),
          ),
        ),
      ),

    call_expression: ($) =>
      prec(
        10,
        seq(
          field(
            "function",
            choice($.identifier, $.member_expression, $.subscript_expression),
          ),
          "(",
          optional(commaSep1($._expression)),
          ")",
        ),
      ),

    member_expression: ($) =>
      prec.left(
        11,
        seq(
          field(
            "object",
            choice($._atom, $.member_expression, $.subscript_expression, $.call_expression),
          ),
          ".",
          field("property", $.identifier),
        ),
      ),

    subscript_expression: ($) =>
      prec.left(
        11,
        seq(
          field(
            "object",
            choice($._atom, $.member_expression, $.subscript_expression, $.call_expression),
          ),
          "[",
          field("index", $._expression),
          "]",
        ),
      ),

    identifier: () => /[A-Za-z_][A-Za-z0-9_]*/,
    percent: () => /-?\d+%/,
    number: () => /\d+/,
    string: () => token(seq('"', repeat(choice(/[^"\\]+/, /\\./)), '"')),
    boolean: () => choice("true", "false", "none"),

    line_comment: () => token(seq("--", /.*/)),
    block_comment: () => token(prec(1, /--\[\[[\s\S]*?\]\]/)),
  },
});

function commaSep1(rule) {
  return seq(rule, repeat(seq(",", rule)));
}
