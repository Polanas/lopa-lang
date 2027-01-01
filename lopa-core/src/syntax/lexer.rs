use logos::Logos;
use std::{fmt, ops::Range, string};

macro_rules! def {
    (
      $(
        $(#[$meta:meta])*
        $variant: ident $(= [$($tt:tt)*])? $(@ $anchor:ident)?
      ),* $(,)?
    ) => {
        #[allow(non_camel_case_types)]
        #[derive(Logos, Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord, Hash)]
        #[logos(extras = Extras)]
        #[repr(u16)]
        pub enum Syntax {
            $(
                $(#[$meta])*
                $variant,
            )*
        }

        impl Syntax {
            $($(pub(crate) const $anchor: Self = Self::$variant;)?)*
        }

        impl fmt::Display for Syntax {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    $(Self::$variant => f.write_str(to_str!($variant, $($($tt)*)?)),)*
                }
            }
        }
    };
}

macro_rules! to_str {
    // IDENT
    ($variant:tt, ) => {
        stringify!($variant)
    };
    // Special case.
    ($variant:tt, '"') => {
        r#"""#
    };
    // This breaks `literal` fragment.
    ($variant:tt, -) => {
        r#"-"#
    };
    // '['
    ($variant:tt, $s:literal) => {
        $s
    };
    // &&
    ($variant:tt, $($tt:tt)+) => {
        stringify!($($tt)+)
    };
}

#[macro_export]
macro_rules! T {
    ["("] => { $crate::syntax::lexer::Syntax::L_PAREN };
    [")"] => { $crate::syntax::lexer::Syntax::R_PAREN };
    ["{"] => { $crate::syntax::lexer::Syntax::L_BRACE};
    ["}"] => { $crate::syntax::lexer::Syntax::R_BRACE};
    ["["] => { $crate::syntax::lexer::Syntax::L_BRACKET};
    ["]"] => { $crate::syntax::lexer::Syntax::R_BRACKET};
    [" "] => { $crate::syntax::lexer::Syntax::WHITESPACE};
    [_] => { $crate::syntax::lexer::Syntax::WILDCARD};
    [?] => { $crate::syntax::lexer::Syntax::MARK};
    [|] => { $crate::syntax::lexer::Syntax::BAR};
    [|=] => { $crate::syntax::lexer::Syntax::BAR_EQ};
    [~] => { $crate::syntax::lexer::Syntax::TILDE};
    [~=] => { $crate::syntax::lexer::Syntax::TILDE_EQ};
    [=] => { $crate::syntax::lexer::Syntax::EQ};
    [==] => { $crate::syntax::lexer::Syntax::EQ2};
    [!=] => { $crate::syntax::lexer::Syntax::NOT_EQ};
    [>] => { $crate::syntax::lexer::Syntax::GT};
    [<] => { $crate::syntax::lexer::Syntax::LT};
    [<=] => { $crate::syntax::lexer::Syntax::LESS_EQ};
    [>=] => { $crate::syntax::lexer::Syntax::GREATER_EQ};
    [,] => { $crate::syntax::lexer::Syntax::COMMA};
    [!] => { $crate::syntax::lexer::Syntax::BANG};
    [;] => { $crate::syntax::lexer::Syntax::SEMI};
    [:] => { $crate::syntax::lexer::Syntax::COLON};
    [.] => { $crate::syntax::lexer::Syntax::DOT};
    [..] => { $crate::syntax::lexer::Syntax::DOT2};
    [...] => { $crate::syntax::lexer::Syntax::DOT3};
    [+] => { $crate::syntax::lexer::Syntax::PLUS};
    [+=] => { $crate::syntax::lexer::Syntax::PLUS_EQ};
    [-] => { $crate::syntax::lexer::Syntax::MINUS};
    [-=] => { $crate::syntax::lexer::Syntax::MINUS_EQ};
    [/] => { $crate::syntax::lexer::Syntax::SLASH};
    [/=] => { $crate::syntax::lexer::Syntax::SLASH_EQ};
    [*] => { $crate::syntax::lexer::Syntax::STAR};
    [*=] => { $crate::syntax::lexer::Syntax::STAR_EQ};
    [%] => { $crate::syntax::lexer::Syntax::PERCENT};
    [#] => { $crate::syntax::lexer::Syntax::HASH};
    [^] => { $crate::syntax::lexer::Syntax::CARET};
    [@] => { $crate::syntax::lexer::Syntax::AT};
    [%=] => { $crate::syntax::lexer::Syntax::PERCENT_EQ};
    [->] => { $crate::syntax::lexer::Syntax::ARROW};
    [=>] => { $crate::syntax::lexer::Syntax::FAT_ARROW};
    [fn] => { $crate::syntax::lexer::Syntax::FN_KW};
    [mut] => { $crate::syntax::lexer::Syntax::MUT_KW};
    [mod] => { $crate::syntax::lexer::Syntax::MOD_KW};
    [new] => { $crate::syntax::lexer::Syntax::NEW_KW};
    [let] => { $crate::syntax::lexer::Syntax::LET_KW};
    [dyn] => { $crate::syntax::lexer::Syntax::DYN_KW};
    [nil] => { $crate::syntax::lexer::Syntax::NIL_KW};
    [root] => { $crate::syntax::lexer::Syntax::ROOT_KW};
    [true] => { $crate::syntax::lexer::Syntax::TRUE_KW};
    [use] => { $crate::syntax::lexer::Syntax::USE_KW};
    [false] => { $crate::syntax::lexer::Syntax::FALSE_KW};
    [super] => { super::lexer::Syntax::SUPER_KW};
    [pub] => { super::lexer::Syntax::PUB_KW};
    [and] => { $crate::syntax::lexer::Syntax::AND_KW};
    [as] => { $crate::syntax::lexer::Syntax::AS_KW};
    [is] => { $crate::syntax::lexer::Syntax::IS_KW};
    [!is] => { $crate::syntax::lexer::Syntax::IS_NOT_KW};
    [is_not] => { $crate::syntax::lexer::Syntax::IS_NOT_KW};
    [not] => { $crate::syntax::lexer::Syntax::NOT_KW};
    [or] => { $crate::syntax::lexer::Syntax::OR_KW};
    [return] => { $crate::syntax::lexer::Syntax::RETURN_KW};
    [if] => { $crate::syntax::lexer::Syntax::IF_KW};
    [else] => { $crate::syntax::lexer::Syntax::ELSE_KW};
    [for] => { $crate::syntax::lexer::Syntax::FOR_KW};
    [continue] => { $crate::syntax::lexer::Syntax::CONTINUE_KW};
    [break] => { $crate::syntax::lexer::Syntax::BREAK_KW};
    [while] => { $crate::syntax::lexer::Syntax::WHILE_KW};
    [loop] => { $crate::syntax::lexer::Syntax::LOOP_KW};
    [in] => { $crate::syntax::lexer::Syntax::IN_KW};
    [struct] => { $crate::syntax::lexer::Syntax::STRUCT_KW};
    [class] => { $crate::syntax::lexer::Syntax::CLASS_KW};
    [trait] => { $crate::syntax::lexer::Syntax::TRAIT_KW};
    [enum] => { $crate::syntax::lexer::Syntax::ENUM_KW};
    [impl] => { $crate::syntax::lexer::Syntax::IMPL_KW};
    [match] => { $crate::syntax::lexer::Syntax::MATCH_KW};
    [self] => { $crate::syntax::lexer::Syntax::SELF_KW};
    [Self] => { $crate::syntax::lexer::Syntax::SELF_TYPE_KW};
    [const] => { $crate::syntax::lexer::Syntax::CONST_KW};
    [static] => { $crate::syntax::lexer::Syntax::STATIC_KW};
    [ident] => { $crate::syntax::lexer::Syntax::IDENT }
}

impl From<Syntax> for u16 {
    fn from(value: Syntax) -> Self {
        value as u16
    }
}

#[derive(Logos, Clone, Copy, PartialEq, Eq, Debug)]
#[allow(non_camel_case_types, clippy::upper_case_acronyms)]
#[logos(extras = Extras)]
enum StringInterpolatinSyntax {
    #[regex(r#"(?:[^{}"]|\{\{|\}\})+"#)]
    STRING_TEXT,
    #[token("{")]
    INTERPOLATION_START,
    #[token("\"")]
    END,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Extras {
    interpolated_strings: Vec<Vec<(Syntax, Range<usize>)>>,
}

def! {
    #[regex(r"([ \t\n])+")]
    WHITESPACE @WHITESPACE_FIRST,

    #[regex(r"//[^\n\r]*?")]
    COMMENT @WHITESPACE_LAST,

    #[regex(r"[0-9A-Za-z_][0-9A-Za-z_]*", priority=1)]
    IDENT = ["identifier"],

    #[regex(r"[\d][\d|_]*\.[\d]+")]
    FLOAT = ["float"],

    #[regex(r"[\d][\d|_]*")]
    INT = ["int"],

    #[regex(r#"""#, lex_string)]
    STRING = ["string"],

    #[regex(r#"\$\""#, lex_interpolated_string)]
    INTERPOLATED_STRING = ["$\""],
    INTERPOLATION_START = ["{"],
    INTERPOLATION_END = ["}"],
    INTERPOLATED_STRING_END = ["\""],

    #[token("_")]
    WILDCARD = ["_"],

    #[token("(")]
    L_PAREN = ["("] @SYMBOL_FIRST,

    #[token(")")]
    R_PAREN = [")"],

    #[token("[")]
    L_BRACKET = ["["],

    #[token("]")]
    R_BRACKET = ["]"],

    #[token("{")]
    L_BRACE = ["{"],

    #[token("}")]
    R_BRACE = ["}"],

    #[token("|")]
    BAR = ["|"],

    #[token("|=")]
    BAR_EQ = ["|="],

    #[token("~")]
    TILDE = ["~"],

    #[token("~=")]
    TILDE_EQ = ["~="],

    #[token("=")]
    EQ = ["="],

    #[token("==")]
    EQ2 = ["=="],

    #[token("<")]
    LT = ["<"],

    #[token(">")]
    GT = [">"],

    #[token("<=")]
    LESS_EQ = ["<="],

    #[token(">=")]
    GREATER_EQ = [">="],

    #[token("!=")]
    NOT_EQ = ["!="],

    #[token(",")]
    COMMA = [","],

    #[token("!")]
    BANG = ["!"],

    #[token(".")]
    DOT = ["."],

    #[token("..")]
    DOT2 = [".."],

    #[token("...")]
    DOT3 = ["..."],

    #[token("+")]
    PLUS = ["+"],

    #[token("+=")]
    PLUS_EQ = ["+="],

    #[token("-")]
    MINUS = ["-"],

    #[token("-=")]
    MINUS_EQ = ["-="],

    #[token("/")]
    SLASH = ["/"],

    #[token("/=")]
    SLASH_EQ = ["/="],

    #[token("*")]
    STAR = ["*"],

    #[token("*=")]
    STAR_EQ = ["*="],

    #[token("%")]
    PERCENT = ["%"],

    #[token("#")]
    HASH = ["#"],

    #[token("^")]
    CARET = ["^"],

    #[token("@")]
    AT = ["@"],

    #[token("%=")]
    PERCENT_EQ = ["%="],

    #[token(";")]
    SEMI = [";"],

    #[token(":")]
    COLON = [":"],

    #[token("?")]
    MARK = ["?"],

    #[token("=>")]
    FAT_ARROW = ["=>"],

    #[token("->")]
    ARROW = ["->"] @SYMBOL_LAST,

    #[token("let")]
    LET_KW = ["let"]  @KEYWORD_FIRST,

    #[token("dyn")]
    DYN_KW = ["dyn"],

    #[token("true")]
    TRUE_KW = ["true"],

    #[token("false")]
    FALSE_KW = ["false"],

    #[token("super")]
    SUPER_KW = ["super"],

    #[token("pub")]
    PUB_KW = ["pub"],

    #[token("and")]
    AND_KW = ["and"],

    #[token("or")]
    OR_KW = ["or"],

    #[token("as")]
    AS_KW = ["as"],

    #[token("is")]
    IS_KW = ["is"],

    #[token("not")]
    NOT_KW = ["not"],

    #[token("!is")]
    IS_NOT_KW = ["!is"],

    #[token("nil")]
    NIL_KW = ["nil"],

    #[token("return")]
    RETURN_KW = ["return"],

    #[token("if")]
    IF_KW = ["if"],

    #[token("else")]
    ELSE_KW = ["else"],

    #[token("for")]
    FOR_KW = ["for"],

    #[token("continue")]
    CONTINUE_KW = ["continue"],

    #[token("break")]
    BREAK_KW = ["break"],

    #[token("while")]
    WHILE_KW = ["while"],

    #[token("loop")]
    LOOP_KW = ["loop"],

    #[token("in")]
    IN_KW = ["in"],

    #[token("struct")]
    STRUCT_KW = ["struct"],

    #[token("new")]
    NEW_KW = ["new"],

    #[token("class")]
    CLASS_KW = ["class"],

    #[token("trait")]
    TRAIT_KW = ["trait"],

    #[token("enum")]
    ENUM_KW = ["enum"],

    #[token("impl")]
    IMPL_KW = ["impl"],

    #[token("match")]
    MATCH_KW = ["match"],

    #[token("self")]
    SELF_KW = ["self"],

    #[token("Self")]
    SELF_TYPE_KW = ["Self"],

    #[token("const")]
    CONST_KW = ["const"],

    #[token("static")]
    STATIC_KW = ["static"],

    #[token("mut")]
    MUT_KW = ["mut"],

    #[token("mod")]
    MOD_KW = ["mod"],

    #[token("root")]
    ROOT_KW = ["root"],

    #[token("use")]
    USE_KW = ["use"],

    #[token("fn")]
    FN_KW = ["fn"] @KEYWORD_LAST,

    EOF,
    ERROR,

    FILE,

    FN_ITEM @ITEM_FIRST,
    STRUCT_ITEM,
    CLASS_ITEM,
    TRAIT_ITEM,
    IMPL_ITEM,
    MOD_ITEM,
    ENUM_ITEM,
    USE_ITEM @ITEM_LAST,
    MEMBER,
    IMPL_MEMBER_ITEM,

    PATH,
    NAME,
    ARG,
    PARAM_LIST,
    PARAM,
    FN_TYPE_PARAM_LIST,
    FN_TYPE_PARAM,
    RETURN_TYPE,
    VARIANT,
    FIELD,
    PARENT,
    CLOSURE_PARAM_LIST,
    CLOSURE_PARAM,
    RECORD_FIELD,
    GENERICS,
    GENERIC_ARGUMENTS,
    TYPE_PARAM,
    TYPE_PARAM_BOUND,
    PATH_SEGMENT,
    VISIBILITY,
    INTERPOLATED_STRING_PART,

    USE_ROOT_PATH @USE_FIRST,
    USE_SUPER_PATH,
    USE_SELF_NAME,
    USE_PATH,
    USE_NAME,
    USE_GLOBAL,
    USE_TREE_LIST @USE_LAST,

    LET_STMT @STMT_FIRST,
    EXPR_STMT @STMT_LAST,

    NILABLE_TYPE @TYPE_EXPR_FIRST,
    PAREN_TYPE,
    PATH_TYPE,
    FN_TYPE,
    UNIT_TYPE,
    TUPLE_TYPE,
    SELF_TYPE,
    DYN_TYPE @TYPE_EXPR_LAST,

    SELF_EXPR @EXPR_FIRST,
    RECORD_EXPR,
    UNIT_EXPR,
    TUPLE_EXPR,
    PATH_EXPR,
    LIT_EXPR,
    INTERPOLATED_STRING_EXPR,
    PAREN_EXPR,
    ASSIGN_EXPR,
    CALL_EXPR,
    INDEX_EXPR,
    RETURN_EXPR,
    IF_EXPR,
    FOR_EXPR,
    WHILE_EXPR,
    LOOP_EXPR,
    BLOCK_EXPR,
    LUA_CHUNK_EXPR,
    BINARY_EXPR,
    UNARY_EXPR,
    CONTINUE_EXPR,
    BREAK_EXPR,
    CLOSURE_EXPR,
    METHOD_EXPR,
    SAFE_METHOD_EXPR,
    FIELD_EXPR,
    SAFE_FIELD_EXPR,
    AS_EXPR,
    IS_EXPR,
    IS_NOT_EXPR @EXPR_LAST,

    NAME_PAT @PAT_FIRST,
    PATH_PAT,
    LIT_PAT,
    PAREN_PAT,
    TUPLE_PAT,
    WILDCARD_PAT @PAT_LAST,

    COMPILER_ATTRIB_LIST,
    COMPILER_ATTRIB,
    COMPILER_ATTRIB_ITEM,
}

#[derive(Clone)]
pub(super) struct Lexer<'a> {
    lexer: logos::Lexer<'a, Syntax>,
    interpolated: Vec<std::vec::IntoIter<(Syntax, Range<usize>)>>,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(input: &'a str) -> Self {
        let lexer = Syntax::lexer(input);
        Self {
            lexer,
            interpolated: Default::default(),
        }
    }

    fn next_interpolated(&mut self) -> Option<(Syntax, Range<usize>)> {
        let last = self.interpolated.last_mut()?;
        let item = last.next();
        if item.is_none() {
            self.interpolated.pop();
        }
        item
    }
}

impl<'a> Iterator for Lexer<'a> {
    type Item = LexToken<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some((token, range)) = self.next_interpolated() {
            return Some(LexToken {
                token,
                text: &self.lexer.source()[range.clone()],
                range,
            });
        }

        let token = self.lexer.next()?.unwrap_or(Syntax::ERROR);

        if token == Syntax::INTERPOLATED_STRING {
            let items = self
                .lexer
                .extras
                .interpolated_strings
                .pop()
                .unwrap()
                .into_iter();
            self.interpolated.push(items);
            let range = self.lexer.span();
            let range = range.start..range.start + 2;
            return Some(LexToken {
                token,
                text: &self.lexer.source()[range.clone()],
                range,
            });
        }

        Some(LexToken {
            token,
            text: self.lexer.slice(),
            range: self.lexer.span(),
        })
    }
}

#[derive(Debug, Clone)]
pub(super) struct LexToken<'a> {
    pub(super) token: Syntax,
    pub(super) text: &'a str,
    pub(super) range: Range<usize>,
}

impl Syntax {
    pub fn prefix_bp(self) -> Option<u8> {
        Some(match self {
            T![!] => 15,
            T![-] => 16,
            _ => return None,
        })
    }

    pub fn infix_bp(self) -> Option<(u8, u8)> {
        Some(match self {
            T![=] => (1, 2),
            T![or] => (3, 4),
            T![and] => (5, 6),
            T![==] | T![!=] => (7, 8),
            T![<] | T![<=] | T![>] | T![>=] => (9, 10),
            T![+] | T![-] => (11, 12),
            T![*] | T![/] | T![%] => (13, 14),
            _ => return None,
        })
    }

    pub fn is_whitespace(self) -> bool {
        (Self::WHITESPACE_FIRST as u16..=Self::WHITESPACE_LAST as u16).contains(&(self as u16))
    }

    pub fn is_keyword(self) -> bool {
        (Self::KEYWORD_FIRST as u16..=Self::KEYWORD_LAST as u16).contains(&(self as u16))
    }

    pub fn is_symbol(self) -> bool {
        (Self::SYMBOL_FIRST as u16..=Self::SYMBOL_LAST as u16).contains(&(self as u16))
    }

    pub fn is_item(self) -> bool {
        (Self::ITEM_FIRST as u16..=Self::ITEM_LAST as u16).contains(&(self as u16))
    }

    pub fn is_member(self) -> bool {
        matches!(self, Self::FIELD | Self::FN_ITEM | Self::VARIANT)
    }

    pub fn is_visibility(self) -> bool {
        matches!(self, Self::SUPER_KW | Self::PUB_KW)
    }

    pub fn is_stmt(self) -> bool {
        (Self::STMT_FIRST as u16..=Self::STMT_LAST as u16).contains(&(self as u16))
    }

    pub fn is_expr(self) -> bool {
        (Self::EXPR_FIRST as u16..=Self::EXPR_LAST as u16).contains(&(self as u16))
    }
    pub fn is_use(self) -> bool {
        (Self::USE_FIRST as u16..=Self::USE_LAST as u16).contains(&(self as u16))
    }

    pub fn is_pattern(self) -> bool {
        (Self::PAT_FIRST as u16..=Self::PAT_LAST as u16).contains(&(self as u16))
    }

    pub fn is_type_expr(self) -> bool {
        (Self::TYPE_EXPR_FIRST as u16..=Self::TYPE_EXPR_LAST as u16).contains(&(self as u16))
    }
}

fn lex_string(lex: &mut logos::Lexer<Syntax>) -> bool {
    let rem = lex.remainder();
    let mut len = 0;

    for c in rem.chars() {
        len += c.len_utf8();

        if c == '"' {
            lex.bump(len);
            return true;
        }
    }
    false
}

fn lex_interpolated_string(lex: &mut logos::Lexer<Syntax>) -> bool {
    let start = lex.span().start;
    let mut tokens = vec![];
    let mut string_lex = lex.clone().morph::<StringInterpolatinSyntax>();
    loop {
        let Some(Ok(interpolation_token)) = string_lex.next() else {
            return false;
        };
        let range = string_lex.span();

        match interpolation_token {
            StringInterpolatinSyntax::STRING_TEXT => tokens.push((Syntax::STRING, range)),
            StringInterpolatinSyntax::INTERPOLATION_START => {
                tokens.push((Syntax::INTERPOLATION_START, range.clone()));

                let mut syntax_lex = string_lex.morph::<Syntax>();
                let mut depth = 1;
                loop {
                    let Some(Ok(token)) = syntax_lex.next() else {
                        return false;
                    };
                    let range = syntax_lex.span();

                    match token {
                        Syntax::L_BRACE => {
                            depth += 1;
                            tokens.push((token, range));
                        }
                        Syntax::R_BRACE => {
                            depth -= 1;
                            if depth == 0 {
                                tokens.push((Syntax::INTERPOLATION_END, range));
                                break;
                            }
                            tokens.push((token, range));
                        }
                        Syntax::INTERPOLATED_STRING => {
                            tokens.push((token, range.start..range.start + 2));
                            syntax_lex
                                .extras
                                .interpolated_strings
                                .pop()
                                .unwrap()
                                .iter()
                                .for_each(|t| tokens.push(t.clone()));
                        }
                        _ => {
                            tokens.push((token, range));
                        }
                    }
                }
                if depth != 0 {
                    return false;
                }
                string_lex = syntax_lex.morph::<StringInterpolatinSyntax>();
            }
            StringInterpolatinSyntax::END => {
                tokens.push((Syntax::INTERPOLATED_STRING_END, range.clone()));
                lex.bump(string_lex.span().end - start - 2);
                lex.extras.interpolated_strings.push(tokens);
                return true;
            }
        }
    }
}

fn lex_single_string(lex: &mut logos::Lexer<Syntax>) -> bool {
    let rem = lex.remainder();
    let mut len = 0;

    for c in rem.chars() {
        len += c.len_utf8();

        if c == '\'' {
            lex.bump(len);
            return true;
        }
    }
    false
}

fn lex_bracket_string(lex: &mut logos::Lexer<Syntax>) -> bool {
    let rem = lex.remainder();
    let mut len = 0;

    let mut chars = rem.chars().peekable();
    while let Some(c) = chars.next() {
        len += c.len_utf8();

        if c == ']' && chars.peek().cloned() == Some(']') {
            lex.bump(len + 1);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod test {
    use itertools::Itertools;
    use logos::Logos;

    use crate::syntax::{
        Syntax,
        lexer::{Extras, Lexer},
    };

    fn tokens(source: &str) -> String {
        let lexer = Lexer::new(source);
        lexer
            .map(|l| format!("{}: {}..{}", l.token, l.range.start, l.range.end))
            .join(",\n")
    }

    #[test]
    fn lexer() {
        insta::assert_snapshot!("func", tokens("fn main() { let x = 5; }"));
        insta::assert_snapshot!("comment", tokens("//hello there\nlet x = 1"));
        insta::assert_snapshot!("numbers", tokens("10 10.0"));
        insta::assert_snapshot!("interpolation", tokens(r#"$"{{{a} +  {b}}}""#));
        insta::assert_snapshot!("interpolation_empty", tokens(r#"$"""#));
        insta::assert_snapshot!("interpolation_err", tokens(r#"$"{a}} + {b}""#));
        insta::assert_snapshot!(
            "interpolated_nested",
            tokens(
                r#"$"
                this_is_crazy = { $"{hi}" }
                ""#
            )
        );
    }
}
