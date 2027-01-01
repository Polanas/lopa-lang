use itertools::{FoldWhile::Continue, Itertools as _};
use std::{cell::Cell, iter::Peekable, ops::Range};

use super::lexer;
use crate::syntax::{
    lexer::{
        LexToken, Lexer,
        Syntax::{self, *},
    },
    token_set::TokenSet,
};

pub const EXPR_FIRST: TokenSet = TokenSet::new(&[
    IDENT,
    INT,
    FLOAT,
    STRING,
    INTERPOLATED_STRING,
    T![true],
    T![false],
    T![-],
    T![nil],
    T![return],
    T![if],
    T!["{"],
    T!["("],
    T![|],
    T![self],
    T![!],
    T![for],
    T![while],
    T![loop],
]);
const TYPE_FIRST: TokenSet = TokenSet::new(&[
    IDENT,
    T![fn],
    T!["("],
    T![Self],
    T![dyn],
    T![root],
    T![super],
]);
const PAT_FIRST: TokenSet = TokenSet::new(&[
    IDENT,
    INT,
    FLOAT,
    STRING,
    TRUE_KW,
    FALSE_KW,
    T!["("],
    T!["["],
])
.union(PATH_FIRST);
const ITEM_TYPE_ITEM: TokenSet = TokenSet::new(&[T![struct], T![enum], T![class]]);
const ITEM_TYPE_FIRST: TokenSet = ITEM_TYPE_ITEM.union(TYPE_FIRST);
const ITEM_FIRST: TokenSet = TokenSet::new(&[
    T![fn],
    T![mod],
    T![impl],
    T![use],
    T![class],
    T![struct],
    T![trait],
    T![enum],
]);
const MEMBER_FIRST: TokenSet = TokenSet::new(&[T![fn], IDENT, T![new]]);
const USE_FIRST: TokenSet = TokenSet::new(&[T!["{"], IDENT, T![*], T![self], T![root], T![super]]);
const PATH_FIRST: TokenSet = TokenSet::new(&[T![root], T![super], T![self], IDENT]);

const GENERIC_ANCHOR: TokenSet = TokenSet::new(&[T![;], T!["{"], T!["("], T![")"], T![:], T![?]]);

const USE_RECOVERY: TokenSet = TokenSet::new(&[]).union(ITEM_FIRST);
// const PATTERN_RECOVERY: TokenSet = TokenSet::new(&[T![=], T![=>], T!["{"]]);
const FN_TYPE_PARAM_LIST_RECOVERY: TokenSet = TokenSet::new(&[T![->], T![")"], IDENT]);
const PARAM_LIST_RECOVERY: TokenSet = TokenSet::new(&[T![->], T!["{"], T![;]]).union(ITEM_FIRST);
const RECORD_LIST_RECOVERY: TokenSet = TokenSet::new(&[T![let], T!["}"], T![,]]);
const MEMBER_RECOVERY: TokenSet = TokenSet::new(&[T!["}"]]).union(ITEM_FIRST);
const ENUM_MEMBER_RECOVERY: TokenSet = TokenSet::new(&[T![;]]).union(MEMBER_RECOVERY);
const CLOSURE_PARAM_LIST_RECOVERY: TokenSet = TokenSet::new(&[T![let], T![|], T!["{"], T![;]]);
const STMT_EXPR_RECOVERY: TokenSet = TokenSet::new(&[T![let], T!["{"], T!["}"]]).union(ITEM_FIRST);
const ARG_LIST_RECOVERY: TokenSet = TokenSet::new(&[T![let], T![")"], T![;], T!["}"]]);
const COMPILER_ATTRIB_RECOVERY: TokenSet = TokenSet::new(&[T![")"], T![@]]).union(ITEM_FIRST);
const GENERICS_RECOVERY: TokenSet = TokenSet::new(&[T!["{"], T![>], T![;]]).union(ITEM_FIRST);
const TUPLE_RECOVERY: TokenSet = TokenSet::new(&[T![")"], T![;]]);

pub fn parse(input: &str) -> (Tree, Vec<ParseError>) {
    let mut p = Parser::new(input);
    p.file();
    p.build_tree()
}

#[derive(Debug)]
enum Event {
    Open { node: Syntax },
    Checkpoint,
    Close,
    Advance { token: Syntax },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SyntaxErrorKind {
    ExpectedToken(Syntax),
    ExpectedExpression,
    ExpectedOperator,
    ExpectedArgument,
    ExpectedStatement,
    ExpectedGeneric,
    ExpectedType,
    ExpectedParameter,
    ExpectedParent,
    ExpectedMember,
    ExpectedVariant,
    ExpectedImplMember,
    ExpectedField,
    ExpectedPathSegment,
    ExpectedPath,
    ExpectedAttribute,
    ExpectedPattern,
    ExpectedItem,
    ExpectedUseDeclaration,
    Other(String),
}

impl std::fmt::Display for SyntaxErrorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ExpectedToken(tok) => return write!(f, "expected {}", tok),
            Self::ExpectedArgument => "expected argument",
            Self::ExpectedStatement => "expected statement",
            Self::ExpectedType => "expected type",
            Self::ExpectedAttribute => "expected attribute",
            Self::ExpectedExpression => "expected expression",
            Self::ExpectedParameter => "expected parameter",
            Self::ExpectedPattern => "expected pattern",
            Self::ExpectedItem => "expected item",
            Self::ExpectedOperator => "expected operator",
            Self::ExpectedField => "expected field",
            Self::ExpectedParent => "expected parent",
            Self::ExpectedMember => "expected member",
            Self::ExpectedVariant => "expected variant",
            Self::ExpectedImplMember => "expected impl member",
            Self::ExpectedGeneric => "expected generic",
            Self::ExpectedPathSegment => "expected path segment",
            Self::ExpectedPath => "expected path",
            Self::ExpectedUseDeclaration => "expected use declaration",
            Self::Other(text) => text,
        }
        .fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseError {
    pub range: Range<usize>,
    pub kind: SyntaxErrorKind,
}

impl ParseError {
    pub fn new(range: Range<usize>, kin: SyntaxErrorKind) -> Self {
        Self { range, kind: kin }
    }
}

struct SavePoint {
    pos: usize,
    event_id: usize,
    error_id: usize,
}

struct Parser<'a> {
    tokens: Vec<LexToken<'a>>,
    pos: usize,
    fuel: Cell<u32>,
    events: Vec<Event>,
    errors: Vec<ParseError>,
    input: &'a str,
    tokens_raw: Peekable<Lexer<'a>>,
    save_point: Option<SavePoint>,
    save_point_errors: Vec<ParseError>,
}

impl<'a> Parser<'a> {
    pub fn new(input: &'a str) -> Self {
        let tokens_raw = Lexer::new(input);
        let tokens = tokens_raw
            .clone()
            .filter(|t| !t.token.is_whitespace())
            .collect_vec();
        Self {
            tokens,
            pos: 0,
            fuel: 1024.into(),
            events: Default::default(),
            errors: Default::default(),
            input,
            tokens_raw: tokens_raw.peekable(),
            save_point: None,
            save_point_errors: Default::default(),
        }
    }

    fn build_tree(self) -> (Tree, Vec<ParseError>) {
        Builder {
            builder: syntree::Builder::new(),
            tokens_raw: self.tokens_raw,
            errors: self.errors,
        }
        .build_tree(&self.events)
    }

    fn set_save_point(&mut self) {
        self.save_point = Some(SavePoint {
            pos: self.pos,
            event_id: self.events.len(),
            error_id: self.errors.len(),
        });
    }

    fn restore_save_point(&mut self, f: impl FnOnce(&mut Self)) {
        let save_point = self.save_point.take().unwrap();

        self.errors
            .drain((save_point.error_id)..(self.errors.len()))
            .for_each(|err| {
                self.save_point_errors.push(err);
            });

        f(self);

        self.pos = save_point.pos;
        self.events
            .drain((save_point.event_id)..(self.events.len()));
        self.save_point_errors.clear();
    }

    fn with_save_point(&mut self, body: impl FnOnce(&mut Self), restore: impl FnOnce(&mut Self)) {
        self.set_save_point();
        body(self);
        self.restore_save_point(restore);
    }

    fn with<R>(&mut self, syntax: Syntax, body: impl FnOnce(&mut Self) -> R) -> R {
        self.start_node(syntax);
        let res = body(self);
        self.finish_node();
        res
    }

    fn with_at<R>(
        &mut self,
        syntax: Syntax,
        checkpoint: usize,
        body: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.start_node_at(checkpoint, syntax);
        let res = body(self);
        self.finish_node();
        res
    }

    fn start_node_at(&mut self, checkpoint: usize, node: Syntax) {
        self.events.insert(checkpoint, Event::Open { node });
    }

    fn start_node(&mut self, node: Syntax) {
        self.events.push(Event::Open { node });
    }

    fn checkpoint(&mut self) -> usize {
        self.events.push(Event::Checkpoint);
        self.events.len()
    }

    fn finish_node(&mut self) {
        self.events.push(Event::Close);
    }

    fn error(&mut self, kind: SyntaxErrorKind) {
        let range = self
            .tokens
            .get(self.pos)
            .map(|LexToken { range, .. }| range.clone())
            .unwrap_or_else(|| self.input.len() - 1..(self.input.len() - 1));
        self.errors.push(ParseError { range, kind });
    }

    fn expect(&mut self, token: Syntax) {
        if self.eat(token) {
            return;
        }
        self.error(SyntaxErrorKind::ExpectedToken(token));
    }

    fn eat(&mut self, token: Syntax) -> bool {
        if self.at(token) {
            self.advance(token);
            true
        } else {
            false
        }
    }

    fn ate(&mut self, token: Syntax) -> bool {
        if self.at(token) {
            self.expect(token);
            true
        } else {
            false
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn at(&self, token: Syntax) -> bool {
        self.nth(0) == token
    }

    fn peek(&self) -> Syntax {
        self.nth(0)
    }

    fn at_any(&self, tokens: TokenSet) -> bool {
        tokens.contains(self.nth(0))
    }

    fn nth(&self, lookahead: usize) -> Syntax {
        if self.fuel.get() == 0 {
            panic!("parser is stuck");
        }
        self.fuel.set(self.fuel.get() - 1);
        self.tokens
            .get(self.pos + lookahead)
            .map_or(Syntax::EOF, |t| t.token)
    }

    fn nth_span(&self, lookahead: usize) -> Range<usize> {
        self.tokens
            .get(self.pos + lookahead)
            .map(|t| t.range.clone())
            .unwrap_or_else(|| {
                let len = self.input.len();
                (len - 1)..(len - 1)
            })
    }

    fn advance_with_error(&mut self, kind: SyntaxErrorKind) {
        self.error(kind);
        self.advance(ERROR);
    }

    fn advance(&mut self, token: Syntax) {
        self.fuel = 1024.into();
        self.events.push(Event::Advance { token });
        self.pos += 1;
    }
}

pub(super) type Tree = syntree::Tree<u16, syntree::FlavorDefault>;
pub(super) type Node<'a> = syntree::Node<'a, u16, syntree::FlavorDefault>;
pub(super) type NodeId = syntree::pointer::PointerUsize;
pub(super) type Children<'a> = syntree::node::Children<'a, u16, syntree::FlavorDefault>;

struct Builder<'a> {
    builder: syntree::Builder<u16>,
    tokens_raw: Peekable<lexer::Lexer<'a>>,
    errors: Vec<ParseError>,
}

impl<'a> Builder<'a> {
    fn skip_whitespace(&mut self) {
        while self
            .tokens_raw
            .peek()
            .map(|t| t.token.is_whitespace())
            .unwrap_or_default()
        {
            let next = self.tokens_raw.next().unwrap();
            if next.token.is_whitespace() {
                self.builder
                    .token(next.token.into(), next.text.len())
                    .unwrap();
            }
        }
    }

    fn build_tree(mut self, events: &[Event]) -> (Tree, Vec<ParseError>) {
        let mut events_iter = events.iter().peekable();
        while let Some(event) = events_iter.next() {
            match event {
                Event::Open { node } => {
                    //we don't want to insert tokens before the first node (fixes a crash on
                    //builder.finish()
                    if node != &FILE {
                        self.skip_whitespace();
                    }
                    self.builder.open((*node).into()).unwrap();
                }
                Event::Close => {
                    self.builder.close().unwrap();
                }
                Event::Advance { token } => {
                    self.skip_whitespace();
                    let Some(next) = self.tokens_raw.next() else {
                        continue;
                    };
                    self.builder
                        .token((*token).into(), next.text.len())
                        .unwrap();

                    if !matches!(events_iter.peek(), Some(Event::Close)) {
                        self.skip_whitespace();
                    }
                }
                Event::Checkpoint => {}
            }
        }
        (self.builder.build().unwrap(), self.errors)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PathKind {
    Expr,
    Type,
}

impl<'a> Parser<'a> {
    fn file(&mut self) {
        self.with(FILE, |this| {
            while !this.eof() {
                this.item();
            }
        })
    }

    fn item(&mut self) {
        self.compiler_attrib_list();
        self.with_visibility(|this, checkpoint| {
            if this.at_any(ITEM_FIRST) {
                match this.peek() {
                    T![fn] => this.fn_item(checkpoint),
                    T![mod] => this.mod_item(checkpoint),
                    T![struct] => this.struct_item(checkpoint),
                    T![impl] => this.impl_item(),
                    T![enum] => this.enum_item(checkpoint),
                    T![use] => this.use_item(checkpoint),
                    T![class] => this.class_item(checkpoint),
                    T![trait] => this.trait_item(checkpoint),
                    _ => {
                        this.advance_with_error(SyntaxErrorKind::ExpectedItem);
                    }
                };
            } else {
                this.advance_with_error(SyntaxErrorKind::ExpectedItem);
            }
        });
    }

    fn with_visibility(&mut self, func: impl FnOnce(&mut Parser, usize)) {
        let checkpoint = self.checkpoint();
        self.visibility();
        func(self, checkpoint);
    }

    fn visibility(&mut self) -> bool {
        if let token @ (T![super] | T![pub]) = self.peek() {
            self.with(VISIBILITY, |this| {
                this.advance(token);
            });
            true
        } else {
            false
        }
    }

    fn use_item(&mut self, checkpoint: usize) {
        self.with_at(USE_ITEM, checkpoint, |this| {
            this.expect(T![use]);
            this.use_tree();
            this.expect(T![;]);
        });
    }

    fn use_tree(&mut self) {
        match self.peek() {
            T!["{"] => self.use_tree_list(),
            T![*] => self.with(USE_GLOBAL, |this| {
                this.expect(T![*]);
            }),
            T![self] => self.with(USE_SELF_NAME, |this| {
                this.expect(T![self]);
            }),
            T![root] => self.with(USE_ROOT_PATH, |this| {
                this.expect(T![root]);
                this.expect(T![:]);
                this.expect(T![:]);
                this.use_tree();
            }),

            T![super] => self.with(USE_SUPER_PATH, |this| {
                this.expect(T![super]);
                this.expect(T![:]);
                this.expect(T![:]);
                this.use_tree();
            }),
            IDENT => {
                if self.nth(1) == T![:] {
                    self.with(USE_PATH, |this| {
                        this.name();
                        this.expect(T![:]);
                        this.expect(T![:]);
                        this.use_tree();
                    });
                } else {
                    self.with(USE_NAME, |this| {
                        this.name();
                    })
                }
            }
            _ => {
                if self.at_any(USE_RECOVERY) {
                    return;
                }
                self.advance_with_error(SyntaxErrorKind::ExpectedUseDeclaration);
            }
        };
    }

    fn use_tree_list(&mut self) {
        self.with(USE_TREE_LIST, |this| {
            this.expect(T!["{"]);
            while !this.at(T!["}"]) && !this.eof() {
                if this.at_any(USE_FIRST) {
                    this.use_tree();
                } else {
                    if this.at_any(USE_RECOVERY) {
                        break;
                    } else {
                        this.advance_with_error(SyntaxErrorKind::ExpectedUseDeclaration);
                    }
                }
                if !this.at(T!["}"]) {
                    this.expect(T![,]);
                }
            }
            this.expect(T!["}"]);
        });
    }

    fn enum_item(&mut self, checkpoint: usize) {
        self.with_at(ENUM_ITEM, checkpoint, |this| {
            this.expect(T![enum]);
            this.name();
            this.generics();
            this.enum_member_list();
        });
    }

    fn enum_member_list(&mut self) {
        self.expect(T!["{"]);
        while !self.at(T!["}"]) && !self.eof() {
            self.compiler_attrib_list();
            if self.at(IDENT) {
                self.variant();
                if !(self.at(T!["}"]) || self.at(T![;])) {
                    self.expect(T![,]);
                }
                if self.at(T![;]) {
                    break;
                }
            } else {
                if self.at_any(MEMBER_RECOVERY) {
                    break;
                }
                self.advance_with_error(SyntaxErrorKind::ExpectedVariant);
            }
        }
        if self.ate(T![;]) {
            self.member_list();
        }
        self.expect(T!["}"]);
    }

    fn variant(&mut self) {
        self.with(VARIANT, |this| {
            this.name();
            if this.ate(T![:]) {
                this.item_type_expr();
            } else if this.ate(T![=]) {
                this.expr();
            }
        });
    }

    fn field(&mut self) {
        self.with(FIELD, |this| {
            this.name();
            this.expect(T![:]);
            this.item_type_expr();
            if this.ate(T![=]) {
                this.expr();
            }
        });
    }

    fn impl_item(&mut self) {
        self.with(IMPL_ITEM, |this| {
            if let next = this.peek()
                && next.is_visibility()
            {
                this.with(VISIBILITY, |this| {
                    this.advance(next);
                })
            }
            this.expect(T![impl]);
            this.generics();
            this.type_expr();
            if this.ate(T![for]) {
                this.type_expr();
            }
            this.expect(T!["{"]);

            while !this.at(T!["}"]) && !this.eof() {
                if this.at(T![fn]) {
                    this.with(IMPL_MEMBER_ITEM, |this| {
                        this.with_visibility(|this, checkpoint| {
                            this.fn_item(checkpoint);
                        });
                    });
                } else {
                    if this.at_any(ITEM_FIRST) {
                        break;
                    } else {
                        this.advance_with_error(SyntaxErrorKind::ExpectedItem);
                    }
                }
            }
            this.expect(T!["}"]);
        });
    }

    fn class_item(&mut self, checkpoint: usize) {
        self.with_at(CLASS_ITEM, checkpoint, |this| {
            this.expect(T![class]);
            this.name();
            this.generics();
            if this.at(T![:]) {
                this.expect(T![:]);
                this.parent();
            }
            this.in_braces(|p| p.member_list());
        });
    }

    fn trait_item(&mut self, checkpoint: usize) {
        self.with_at(TRAIT_ITEM, checkpoint, |this| {
            this.expect(T![trait]);
            this.name();
            this.generics();
            if this.at(T![:]) {
                this.expect(T![:]);
                this.parents();
            }
            this.in_braces(|p| p.member_list());
        });
    }

    fn struct_item(&mut self, checkpoint: usize) {
        self.with_at(STRUCT_ITEM, checkpoint, |this| {
            this.expect(T![struct]);
            this.name();
            this.generics();
            this.in_braces(|p| p.member_list());
        });
    }

    fn in_braces(&mut self, func: impl FnOnce(&mut Parser)) {
        self.expect(T!["{"]);
        func(self);
        self.expect(T!["}"]);
    }

    fn member_list(&mut self) {
        while !self.at(T!["}"]) && !self.eof() {
            self.compiler_attrib_list();
            if self.at_any(MEMBER_FIRST) {
                self.member();
            } else {
                if self.at_any(MEMBER_RECOVERY) {
                    break;
                }
                self.advance_with_error(SyntaxErrorKind::ExpectedMember);
            }
        }
    }

    fn member(&mut self) {
        self.with(MEMBER, |this| {
            if this.at(T![fn]) {
                let checkpoint = this.checkpoint();
                this.fn_item(checkpoint);
            } else {
                this.field();
                this.expect(T![;]);
            }
        })
    }

    fn parents(&mut self) {
        self.parent();
        while self.ate(T![+]) && !self.eof() {
            self.parent();
        }
    }

    fn parent(&mut self) {
        self.with(PARENT, |this| {
            this.type_path();
        })
    }

    fn mod_item(&mut self, checkpoint: usize) {
        self.with_at(MOD_ITEM, checkpoint, |this| {
            this.expect(T![mod]);
            this.name();

            if this.ate(T![;]) {
                return;
            }

            this.expect(T!["{"]);
            while !this.at(T!["}"]) && !this.eof() {
                this.item();
            }
            this.expect(T!["}"]);
        })
    }

    fn fn_item(&mut self, checkpoint: usize) {
        self.with_at(FN_ITEM, checkpoint, |this| {
            if let next = this.peek()
                && next.is_visibility()
            {
                this.with(VISIBILITY, |this| {
                    this.advance(next);
                })
            }
            this.expect(T![fn]);
            this.name();
            this.generics();
            this.param_list();
            if this.at(T![->]) {
                this.return_type();
            }

            match this.peek() {
                T!["{"] => {
                    this.block();
                }
                T![;] => {
                    this.expect(T![;]);
                }
                _ => {
                    this.error(SyntaxErrorKind::ExpectedToken(T!["{"]));
                }
            }
        })
    }

    fn param_list(&mut self) {
        self.with(PARAM_LIST, |this| {
            this.expect(T!["("]);
            while !this.at(T![")"]) && !this.eof() {
                this.compiler_attrib_list();
                if this.at_any(PAT_FIRST) || this.at(T![self]) {
                    this.param();
                    if !this.at(T![")"]) {
                        this.expect(T![,]);
                    }
                } else {
                    if this.at_any(PARAM_LIST_RECOVERY) {
                        break;
                    }
                    this.advance_with_error(SyntaxErrorKind::ExpectedParameter);
                }
            }
            this.expect(T![")"]);
        })
    }

    fn param(&mut self) {
        self.with(PARAM, |this| {
            if !this.ate(T![self]) {
                this.pattern();
                this.expect(T![:]);
                this.type_expr();
                if this.ate(T![=]) {
                    this.expr();
                }
            }
        })
    }

    fn pattern(&mut self) {
        match self.peek() {
            token @ (INT | FLOAT | STRING | TRUE_KW | FALSE_KW) => {
                self.with(LIT_PAT, |this| {
                    this.ate(token);
                });
            }
            T![mut] | IDENT => {
                let checkpoint = self.checkpoint();
                self.ate(T![mut]);
                if self.nth(1) == T![:] && self.nth(2) == T![:] {
                    self.with_at(PATH_PAT, checkpoint, |this| {
                        this.expr_path();
                    });
                } else {
                    self.with_at(NAME_PAT, checkpoint, |this| {
                        this.name();
                    });
                }
            }
            T!["("] => {
                let checkpoint = self.checkpoint();
                self.expect(T!["("]);
                self.pattern();
                if self.at(T![")"]) {
                    self.with_at(PAREN_PAT, checkpoint, |this| {
                        this.expect(T![")"]);
                    });
                } else {
                    self.with_at(TUPLE_PAT, checkpoint, |this| {
                        this.ate(T![,]);
                        this.tuple_pattern();
                        this.expect(T![")"]);
                    });
                }
            }
            T![_] => self.with(WILDCARD_PAT, |this| {
                this.expect(T![_]);
            }),
            _ => {
                self.error(SyntaxErrorKind::ExpectedPattern);
            }
        }
    }

    fn tuple_pattern(&mut self) {
        while !self.at(T![")"]) && !self.eof() {
            if self.at_any(PAT_FIRST) {
                self.pattern();
                if !self.at(T![")"]) {
                    self.expect(T![,]);
                }
            } else {
                if self.at_any(TUPLE_RECOVERY) {
                    break;
                } else {
                    self.advance_with_error(SyntaxErrorKind::ExpectedType);
                }
            }
        }
    }

    fn return_type(&mut self) {
        self.with(RETURN_TYPE, |this| {
            this.expect(T![->]);
            this.type_expr();
        });
    }

    fn item_type_expr(&mut self) {
        let checkpoint = self.checkpoint();
        if self.visibility() && !self.at_any(ITEM_TYPE_ITEM) {
            self.advance_with_error(SyntaxErrorKind::ExpectedType);
            return;
        }
        if self.at_any(ITEM_TYPE_FIRST) {
            match self.peek() {
                T![struct] => self.struct_item(checkpoint),
                T![class] => self.class_item(checkpoint),
                T![enum] => self.enum_item(checkpoint),
                _ => self.type_expr(),
            }
        } else {
            self.advance_with_error(SyntaxErrorKind::ExpectedType);
        }
    }

    fn type_expr(&mut self) {
        if self.at_any(TYPE_FIRST) {
            let checkpoint = self.checkpoint();

            match self.peek() {
                T![fn] => {
                    self.fn_type();
                }
                T![Self] => {
                    self.with(SELF_TYPE, |this| {
                        this.expect(T![Self]);
                    });
                    if self.ate(T![?]) {
                        self.with_at(NILABLE_TYPE, checkpoint, |_| {});
                    }
                }
                T![dyn] => self.with(DYN_TYPE, |this| {
                    this.expect(T![dyn]);
                    this.dyn_bounds();
                }),
                T!["("] => {
                    self.expect(T!["("]);
                    if self.at(T![")"]) {
                        self.with_at(UNIT_TYPE, checkpoint, |this| {
                            this.expect(T![")"]);
                        })
                    } else {
                        self.type_expr();
                        if self.at(T![")"]) {
                            self.with_at(PAREN_TYPE, checkpoint, |this| {
                                this.expect(T![")"]);
                            })
                        } else {
                            self.with_at(TUPLE_TYPE, checkpoint, |this| {
                                this.ate(T![,]);
                                this.tuple_type();
                                this.expect(T![")"]);
                            });
                        }
                    }
                    if self.ate(T![?]) {
                        self.with_at(NILABLE_TYPE, checkpoint, |_| {});
                    }
                }
                _ => {
                    self.with(PATH_TYPE, |this| {
                        this.type_path();
                    });
                    if self.ate(T![?]) {
                        self.with_at(NILABLE_TYPE, checkpoint, |_| {});
                    }
                }
            }
        } else {
            self.advance_with_error(SyntaxErrorKind::ExpectedType);
        }
    }

    fn dyn_bounds(&mut self) {
        self.type_expr();
        while self.ate(T![+]) {
            self.type_expr();
        }
    }

    fn tuple_type(&mut self) {
        while !self.at(T![")"]) && !self.eof() {
            if self.at_any(TYPE_FIRST) {
                self.type_expr();
                if !self.at(T![")"]) {
                    self.expect(T![,]);
                }
            } else {
                if self.at_any(TUPLE_RECOVERY) {
                    break;
                } else {
                    self.advance_with_error(SyntaxErrorKind::ExpectedType);
                }
            }
        }
    }

    fn expr_path(&mut self) {
        self.path(PathKind::Expr);
    }

    fn type_path(&mut self) {
        self.path(PathKind::Type);
    }

    fn path(&mut self, kind: PathKind) {
        self.with(PATH, |this| {
            if this.at_any(PATH_FIRST) {
                this.path_segment(kind);
            } else {
                this.advance_with_error(SyntaxErrorKind::ExpectedPath);
                return;
            }

            while this.at_path_sep(0) && !this.eof() {
                this.expect(T![:]);
                this.expect(T![:]);

                if this.at_any(PATH_FIRST) {
                    this.path_segment(kind);
                } else {
                    this.advance_with_error(SyntaxErrorKind::ExpectedPathSegment);
                    break;
                }
            }
        });
        // if self.at_any(TokenSet::new(&[IDENT, ROOT_KW, SUPER_KW])) {
        //     self.with(PATH, |this| {
        //         if this.at(T![root]) {
        //             this.expect(T![root]);
        //         } else if this.at(T![super]) {
        //             this.expect(T![super]);
        //         } else {
        //             this.expect(IDENT);
        //         }
        //         let mut at_super = this.at(T![super]);
        //         while this.at_path_sep(0) && !this.at(EOF) {
        //             this.expect(T![:]);
        //             this.expect(T![:]);
        //             if !is_type_path && this.at(T![<]) {
        //                 this.generic_args();
        //                 return;
        //             }
        //             if this.at(T![super]) && at_super {
        //                 this.expect(T![super]);
        //             } else {
        //                 at_super = false;
        //                 this.expect(IDENT);
        //             }
        //         }
        //         if this.at(T![<]) {
        //             this.generic_args();
        //         }
        //     });
        // }
    }

    fn can_parse_generic_args(&mut self) -> bool {
        let mut result = true;
        self.with_save_point(
            |this| this.generic_args(),
            |this| {
                if !this.save_point_errors.is_empty() {
                    result = false;
                }

                if !GENERIC_ANCHOR.contains(this.nth(0)) {
                    result = false;
                }
            },
        );
        result
    }

    fn path_segment(&mut self, kind: PathKind) {
        self.with(PATH_SEGMENT, |this| match this.peek() {
            T![root] => {
                this.expect(T![root]);
            }
            T![super] => {
                this.expect(T![super]);
            }
            T![self] => {
                this.expect(T![self]);
            }
            _ => {
                this.expect(IDENT);
                if this.at(T![<]) {
                    match kind {
                        PathKind::Expr => {
                            if this.can_parse_generic_args() {
                                this.generic_args();
                            }
                        }
                        PathKind::Type => this.generic_args(),
                    }
                }
            }
        });
    }

    fn fn_type(&mut self) {
        self.with(FN_TYPE, |this| {
            this.expect(T![fn]);
            this.fn_type_param_list();
            if this.at(T![->]) {
                this.return_type();
            }
        });
    }

    fn fn_type_param_list(&mut self) {
        self.with(FN_TYPE_PARAM_LIST, |this| {
            this.expect(T!["("]);
            while !this.at(T![")"]) && !this.eof() {
                if this.at_any(TYPE_FIRST) || this.at(IDENT) {
                    this.fn_type_param();
                    if !this.at(T![")"]) {
                        this.expect(T![,]);
                    }
                } else {
                    if this.at_any(FN_TYPE_PARAM_LIST_RECOVERY) {
                        break;
                    }
                    this.advance_with_error(SyntaxErrorKind::ExpectedParameter);
                }
            }
            this.expect(T!(")"));
        })
    }

    fn fn_type_param(&mut self) {
        self.with(FN_TYPE_PARAM, |this| {
            if this.nth(1) == T![:] {
                this.name();
                this.expect(T![:]);
            }
            this.type_expr();
        })
    }

    fn expr(&mut self) {
        self.expr_bp(0);
    }

    fn expr_bp(&mut self, min_bp: u8) {
        let checkpoint = self.checkpoint();

        match self.peek().prefix_bp() {
            Some(rbp) => {
                self.with(UNARY_EXPR, |this| {
                    this.expect(this.peek());
                    this.expr_bp(rbp);
                });
            }
            None => {
                if self.prefix_expr().is_none() {
                    return;
                }
            }
        };

        loop {
            let op = self.peek();

            let Some((left_bp, right_bp)) = op.infix_bp() else {
                break;
            };

            if left_bp < min_bp {
                break;
            }

            self.expect(op);

            if self.at_any(EXPR_FIRST) {
                self.with_at(BINARY_EXPR, checkpoint, |this| this.expr_bp(right_bp));
            } else {
                self.advance_with_error(SyntaxErrorKind::ExpectedExpression);
            }
        }
    }

    fn prefix_expr(&mut self) -> Option<()> {
        let token = self.peek();
        let checkpoint = self.checkpoint();
        match token {
            T![for] => self.for_expr(),
            T![while] => self.while_expr(),
            T![loop] => self.loop_expr(),
            T![return] => self.return_expr(),
            T![if] => self.if_expr(),
            INT | FLOAT | STRING | TRUE_KW | FALSE_KW | NIL_KW => {
                self.with(LIT_EXPR, |this| {
                    this.ate(token);
                });
            }
            INTERPOLATED_STRING => {
                self.interpolated_string_expr();
            }
            T!["("] => {
                let checkpoint = self.checkpoint();
                self.expect(T!["("]);

                if self.at(T![")"]) {
                    self.with_at(UNIT_EXPR, checkpoint, |this| {
                        this.expect(T![")"]);
                    })
                } else {
                    self.expr();
                    if self.at(T![")"]) {
                        self.with_at(PAREN_EXPR, checkpoint, |this| {
                            this.expect(T![")"]);
                        });
                    } else {
                        self.with_at(TUPLE_EXPR, checkpoint, |this| {
                            this.ate(T![,]);
                            this.tuple_expr();
                            this.expect(T![")"]);
                        })
                    }
                }
            }
            T!["{"] => {
                self.block();
            }
            T![|] => {
                self.closure_expr();
            }
            T![self] => {
                self.with(SELF_EXPR, |this| this.expect(T![self]));
            }
            IDENT => {
                let checkpoint = self.checkpoint();
                self.expr_path();

                if self.at(T!["{"])
                    && ((self.nth(1) == IDENT && self.nth(2) == T![:]) || self.nth(1) == T!["}"])
                {
                    self.with_at(RECORD_EXPR, checkpoint, |this| this.record_field_list());
                } else {
                    self.with_at(PATH_EXPR, checkpoint, |_| {});
                }
            }
            _ => {
                self.advance_with_error(SyntaxErrorKind::ExpectedExpression);
                return None;
            }
        }
        'outer: loop {
            match self.peek() {
                T!["("] => {
                    self.with_at(CALL_EXPR, checkpoint, |this| this.arg_list());
                }
                T!["["] => {
                    self.with_at(INDEX_EXPR, checkpoint, |this| this.index());
                }
                T![?] | T![.] => {
                    let safe_call = self.ate(T![?]);
                    self.expect(T![.]);
                    self.name();
                    'inner: {
                        if self.at(T![<]) && self.can_parse_generic_args() {
                            self.generic_args();

                            if self.at(T!["("]) {
                                self.arg_list();
                                break 'inner;
                            }
                        }
                        if self.at(T!["("]) {
                            self.arg_list();
                            break 'inner;
                        }
                        if safe_call {
                            self.with_at(FIELD_EXPR, checkpoint, |this| {
                                this.with_at(SAFE_FIELD_EXPR, checkpoint, |_| {});
                            })
                        } else {
                            self.with_at(FIELD_EXPR, checkpoint, |_| {})
                        }
                        continue 'outer;
                    }

                    if safe_call {
                        self.with_at(METHOD_EXPR, checkpoint, |this| {
                            this.with_at(SAFE_METHOD_EXPR, checkpoint, |_| {});
                        })
                    } else {
                        self.with_at(METHOD_EXPR, checkpoint, |_| {})
                    }
                }
                _ => break,
            }
        }

        match self.peek() {
            T![!is] => {
                self.with_at(IS_NOT_EXPR, checkpoint, |this| {
                    this.expect(T![!is]);
                    this.pattern();
                });
            }
            T![is] => {
                self.with_at(IS_EXPR, checkpoint, |this| {
                    this.expect(T![is]);
                    this.pattern();
                });
            }
            T![as] => {
                self.with_at(AS_EXPR, checkpoint, |this| {
                    this.expect(T![as]);
                    this.type_expr();
                });
            }
            _ => {}
        }
        Some(())
    }

    fn interpolated_string_expr(&mut self) {
        self.with(INTERPOLATED_STRING_EXPR, |this| {
            this.expect(INTERPOLATED_STRING);
            while !this.at(INTERPOLATED_STRING_END) && !this.eof() {
                if this.at(STRING) {
                    this.expect(this.peek());
                    continue;
                }
                if this.ate(INTERPOLATION_START) {
                    this.expr();
                    this.expect(INTERPOLATION_END);
                }
            }
            this.expect(INTERPOLATED_STRING_END);
        });
    }

    fn loop_expr(&mut self) {
        self.with(LOOP_EXPR, |this| {
            this.expect(T![loop]);
            this.block();
        });
    }

    fn while_expr(&mut self) {
        self.with(WHILE_EXPR, |this| {
            this.expect(T![while]);
            this.expr();
            this.block();
        });
    }

    fn for_expr(&mut self) {
        self.with(FOR_EXPR, |this| {
            this.expect(T![for]);
            this.pattern();
            this.expect(T![in]);
            this.expr();
            this.block();
        })
    }

    fn tuple_expr(&mut self) {
        while !self.at(T![")"]) && !self.eof() {
            if self.at_any(EXPR_FIRST) {
                self.expr();
                if !self.at(T![")"]) {
                    self.expect(T![,]);
                }
            } else {
                if self.at_any(TUPLE_RECOVERY) {
                    break;
                } else {
                    self.advance_with_error(SyntaxErrorKind::ExpectedExpression);
                }
            }
        }
    }

    fn record_field_list(&mut self) {
        self.expect(T!["{"]);
        while !self.at(T!["}"]) && !self.eof() {
            if self.at(IDENT) {
                self.record_field();
            } else {
                if self.at_any(RECORD_LIST_RECOVERY) {
                    break;
                }
                self.advance_with_error(SyntaxErrorKind::ExpectedField);
            }
        }
        self.expect(T!["}"]);
    }

    fn record_field(&mut self) {
        self.with(RECORD_FIELD, |this| {
            this.name();
            this.expect(T![:]);
            this.expr();
            if !this.at(T!["}"]) {
                this.expect(T![,]);
            }
        });
    }

    fn closure_expr(&mut self) {
        self.with(CLOSURE_EXPR, |this| {
            this.closure_param_list();
            if this.at(T![->]) {
                this.return_type();
            }
            this.expr();
        })
    }

    fn closure_param_list(&mut self) {
        self.with(CLOSURE_PARAM_LIST, |this| {
            this.expect(T![|]);
            while !this.at(T![|]) && !this.eof() {
                if this.at_any(PAT_FIRST) {
                    this.closure_param();
                } else {
                    if this.at_any(CLOSURE_PARAM_LIST_RECOVERY) {
                        break;
                    }
                    this.advance_with_error(SyntaxErrorKind::ExpectedParameter);
                }
            }
            this.expect(T![|]);
        });
    }
    fn closure_param(&mut self) {
        self.with(CLOSURE_PARAM, |this| {
            this.pattern();
            if this.ate(T![:]) {
                this.type_expr();
            }
            if !this.at(T![|]) {
                this.expect(T![,]);
            }
        });
    }

    fn if_expr(&mut self) {
        self.with(IF_EXPR, |this| {
            this.expect(T![if]);
            this.expr();
            this.block();
            if this.ate(T![else]) {
                if this.at(T![if]) {
                    this.if_expr();
                } else {
                    this.block();
                }
            }
        });
    }

    fn return_expr(&mut self) {
        self.with(RETURN_EXPR, |this| {
            this.expect(T![return]);
            if this.at_any(EXPR_FIRST) {
                this.expr();
            }
        })
    }

    fn arg_list(&mut self) {
        self.expect(T!["("]);
        while !self.at(T![")"]) && !self.eof() {
            if self.at_any(EXPR_FIRST) {
                self.arg();
                if !self.at(T![")"]) {
                    self.expect(T![,]);
                }
            } else {
                if self.at_any(ARG_LIST_RECOVERY) {
                    break;
                } else {
                    self.advance_with_error(SyntaxErrorKind::ExpectedArgument);
                }
            }
        }
        self.expect(T![")"]);
    }

    fn index(&mut self) {
        self.expect(T!["["]);
        self.expr();
        self.expect(T!["]"]);
    }

    fn arg(&mut self) {
        self.with(ARG, |this| {
            let has_label = this.nth(1) == T![:];
            if has_label {
                this.name();
                this.expect(T![:]);
            }
            if this.at_any(EXPR_FIRST) || !has_label {
                this.expr();
            }
        });
    }

    fn generic_args(&mut self) {
        self.with(GENERIC_ARGUMENTS, |this| {
            this.expect(T![<]);
            while !this.at(T![>]) && !this.eof() {
                if this.at_any(TYPE_FIRST) {
                    this.type_expr();
                } else {
                    if this.at_any(TokenSet::new(&[T![>], T![;]])) {
                        break;
                    } else {
                        this.advance_with_error(SyntaxErrorKind::ExpectedType);
                    }
                }
                if !this.at(T![>]) {
                    this.expect(T![,]);
                }
            }
            this.expect(T![>]);
        });
    }

    fn generics(&mut self) {
        if !self.at(T![<]) {
            return;
        }
        self.with(GENERICS, |this| {
            this.expect(T![<]);
            while !this.at(T![>]) && !this.eof() {
                if this.at(IDENT) {
                    this.type_param();
                    if !this.at(T![>]) {
                        this.expect(T![,]);
                    }
                } else {
                    if this.at_any(GENERICS_RECOVERY) {
                        break;
                    } else {
                        this.advance_with_error(SyntaxErrorKind::ExpectedGeneric);
                    }
                }
            }
            this.expect(T![>]);
        });
    }

    fn type_param(&mut self) {
        self.with(TYPE_PARAM, |this| {
            this.name();
            if this.at(T![:]) {
                this.expect(T![:]);
                this.type_expr();
                while this.at(T![+]) {
                    this.expect(T![+]);
                    this.type_expr();
                }
            }
        });
    }

    fn block(&mut self) {
        self.with(BLOCK_EXPR, |this| {
            this.expect(T!["{"]);
            while !this.at(T!["}"]) && !this.eof() {
                this.compiler_attrib_list();
                match this.peek() {
                    T![let] => this.stmt_let(),
                    T![;] => {
                        this.expect(T![;]);
                    }
                    _ => {
                        if this.at_any(EXPR_FIRST) {
                            this.stmt_expr();
                        } else {
                            if this.at_any(STMT_EXPR_RECOVERY) {
                                break;
                            }

                            this.advance_with_error(SyntaxErrorKind::ExpectedStatement);
                        }
                    }
                }
            }

            this.expect(T!["}"]);
        });
    }

    fn stmt_expr(&mut self) {
        self.with(EXPR_STMT, |this| {
            this.expr();

            if this.at(T![;]) {
                this.expect(T![;]);
            } else {
                if !this.at(T!["}"]) {
                    this.expect(T![;]);
                }
            }
        })
    }

    fn stmt_let(&mut self) {
        self.with(LET_STMT, |this| {
            this.expect(T![let]);
            this.pattern();
            if this.ate(T![:]) {
                this.type_expr();
            }
            this.expect(T![=]);
            this.expr();
            this.expect(T![;]);
        })
    }

    fn compiler_attrib_list(&mut self) {
        if !self.at(T![@]) {
            return;
        }
        self.with(COMPILER_ATTRIB_LIST, |this| {
            while this.at(T![@]) {
                this.compiler_attrib();
            }
        });
    }

    fn compiler_attrib(&mut self) {
        self.with(COMPILER_ATTRIB, |this| {
            this.expect(T![@]);
            this.name();

            if !this.ate(T!["("]) {
                return;
            }

            while !this.at(T![")"]) && !this.eof() {
                if this.at_any(EXPR_FIRST) {
                    this.compiler_attrib_item();
                } else {
                    if this.at_any(COMPILER_ATTRIB_RECOVERY) {
                        break;
                    }
                    this.advance_with_error(SyntaxErrorKind::ExpectedAttribute);
                }
            }
            this.expect(T![")"]);
        });
    }

    fn compiler_attrib_item(&mut self) {
        self.with(COMPILER_ATTRIB_ITEM, |this| {
            this.expr();
            if this.ate(T![=]) {
                this.expr();
            }
            if !this.at(T![")"]) {
                this.expect(T![,]);
            }
        });
    }

    fn at_path_sep(&self, lookahead: usize) -> bool {
        self.nth(lookahead) == self.nth(1 + lookahead) && self.nth(lookahead) == T![:]
    }

    fn name(&mut self) {
        self.with(NAME, |this| {
            this.expect(IDENT);
        })
    }
}

#[cfg(test)]
mod test {
    use itertools::Itertools;

    use crate::syntax::ast::NodeExt;

    use super::{Parser, PathKind, Syntax};

    fn parse_rec(source: &str, child: super::Node<'_>, result: &mut String, depth: usize) {
        (0..depth).for_each(|_| result.push_str("  "));
        result.push_str(&format!(
            "{:?}: {}..{}{}",
            child.kind(),
            child.range().start,
            child.range().end,
            if child.is_empty() && child.value() != Syntax::WHITESPACE.into() {
                format!(" \"{}\"", &source[child.range()])
            } else {
                String::from(" ")
            }
        ));
        result.push('\n');
        if child.is_empty() {
            return;
        }
        for child in child.children() {
            parse_rec(source, child, result, depth + 1);
        }
    }

    #[track_caller]
    fn try_parse(source: &str, f: impl FnOnce(&mut Parser)) -> (String, Vec<super::ParseError>) {
        let mut parser = Parser::new(source);
        f(&mut parser);
        let (tree, errors) = parser.build_tree();
        let mut result = String::new();

        parse_rec(source, tree.first().unwrap(), &mut result, 0);
        (result, errors)
    }

    #[track_caller]
    fn parse(source: &str, f: impl FnOnce(&mut Parser)) -> String {
        let (result, errs) = try_parse(source, f);
        if !errs.is_empty() {
            format!(
                "{result}\nerrors:\n{}",
                errs.into_iter()
                    .map(|e| format!("  {}, at: {}", e.kind, &source[e.range]))
                    .join(",\n")
            )
        } else {
            result
        }
    }

    fn parse_with_err(source: &str, f: impl FnOnce(&mut Parser)) -> String {
        let (mut result, errs) = try_parse(source, f);
        if !errs.is_empty() {
            let mut output = String::new();
            for err in errs {
                output.push_str(&format!("  {:?}, token: {}", err.kind, &source[err.range]));
                output.push('\n');
            }
            result.push_str("\nerrors: \n");
            result.push_str(&output);
        }
        result
    }

    #[test]
    fn module() {
        insta::assert_snapshot!(parse("fn some_func(){}", |p| p.file()));
        insta::assert_snapshot!(parse(
            "struct X {
        }
        impl X {
              fn test() {}
        }",
            |p| p.file()
        ));
    }

    #[test]
    fn mod_item() {
        insta::assert_snapshot!(parse("mod my_mod { fn some_item() {} }", |p| p.mod_item(0)));
        insta::assert_snapshot!(parse("mod my_mod;", |p| p.mod_item(0)));
    }

    #[test]
    fn impl_item() {
        insta::assert_snapshot!(parse(
            "impl Debug for Vec2 {
                fn debug_fmt(self, f: Formatter) {
                }
            }",
            |p| p.impl_item()
        ));
        insta::assert_snapshot!(parse(
            "impl Vec2 {
                fn length();
                fn unit(self) -> Self; 
            }",
            |p| p.impl_item()
        ));
        insta::assert_snapshot!(parse(
            "impl Vec2 {
            }",
            |p| p.impl_item()
        ));
        insta::assert_snapshot!(parse(
            "impl<A: C + B, D> Generic for MyType<A,B> {
            }",
            |p| p.impl_item(),
        ));
    }

    #[test]
    fn fn_item() {
        insta::assert_snapshot!(parse(
            "pub fn test(a: int, b: string, @label(indeed_c) c: bool) -> int { stmt; }",
            |p| p.fn_item(0)
        ));
        insta::assert_snapshot!(parse(
            "super fn test() {
              let x: string = { 10 };
        }",
            |p| p.fn_item(0)
        ));
        insta::assert_snapshot!(parse("fn identity<T>() -> T { }", |p| p.fn_item(0)));
        insta::assert_snapshot!(parse("fn some_fuc(@label(not_a) a: int) { }", |p| p.fn_item(0)));
    }

    #[test]
    fn path() {
        insta::assert_snapshot!(parse("a : : b : : c", |p| p.expr_path()));
        insta::assert_snapshot!(parse("root::hello", |p| p.expr_path()));
        insta::assert_snapshot!(parse("hey<A,B,C>", |p| p.expr_path()));
        insta::assert_snapshot!(parse("hey<A,B,C>", |p| p.type_path()));
    }

    #[test]
    fn path_segment() {
        insta::assert_snapshot!(parse("A", |p| p.path_segment(PathKind::Expr)));
        insta::assert_snapshot!(parse("root", |p| p.path_segment(PathKind::Expr)));
        insta::assert_snapshot!(parse("super", |p| p.path_segment(PathKind::Expr)));
        insta::assert_snapshot!(parse("G<T1,T2>", |p| p.path_segment(PathKind::Expr)));
        insta::assert_snapshot!(parse("self::field", |p| p.path_segment(PathKind::Expr)));
    }

    #[test]
    fn name() {
        insta::assert_snapshot!(parse("some_name", |p| p.name()));
    }

    #[test]
    fn return_type() {
        insta::assert_snapshot!(parse("-> SomeType", |p| p.return_type()));
    }

    #[test]
    fn param() {
        insta::assert_snapshot!(parse("param: type,", |p| p.param()));
    }

    #[test]
    fn param_list() {
        insta::assert_snapshot!(parse("(a: int, b : string)", |p| p.param_list()));
    }

    #[test]
    fn type_expr() {
        insta::assert_snapshot!(parse("int", |p| p.type_expr()));
        insta::assert_snapshot!(parse("NotInt", |p| p.type_expr()));
        insta::assert_snapshot!(parse("fn(a : int, string) -> Result", |p| p.type_expr()));
        insta::assert_snapshot!(parse("(dyn Debug + Foo<T> + Bar<X,Y>)?", |p| p.type_expr()));
        insta::assert_snapshot!(parse("Generic::Path<A,B>::Yay", |p| p.type_expr()));
        insta::assert_snapshot!(parse("(int, string, yo,)", |p| p.type_expr()));
        insta::assert_snapshot!(parse("((),)", |p| p.type_expr()));
    }

    #[test]
    fn stmt_expr() {
        insta::assert_snapshot!(parse("a;", |p| {
            p.stmt_expr();
        }));
        insta::assert_snapshot!(parse("1+1;", |p| { p.stmt_expr() }));
        insta::assert_snapshot!(parse("print();", |p| { p.stmt_expr() }));
        insta::assert_snapshot!(parse("no_semi % idk;", |p| { p.stmt_expr() }));
        insta::assert_snapshot!(parse("vec2 { };", |p| { p.stmt_expr() }));
    }

    #[test]
    fn stmt_let() {
        insta::assert_snapshot!(parse("let x = 1;", |p| p.stmt_let()));
        insta::assert_snapshot!(parse("let (a,b,c,): (int, int, int,) = (1,2,3,);", |p| p
            .stmt_let()));
        insta::assert_snapshot!(parse("let $\"\" = 1;", |p| p.stmt_let()));
    }

    #[test]
    fn block() {
        insta::assert_snapshot!(parse("{ }", |p| p.block()));
        insta::assert_snapshot!(parse("{ 1 }", |p| p.block()));
        insta::assert_snapshot!(parse("{ something; something_else; }", |p| p.block()));
        insta::assert_snapshot!(parse("{ vec2 { a : 1 }; }", |p| p.block()));
        insta::assert_snapshot!(
            "invalid_block",
            parse_with_err(
                "{
                    let x = 1;
                    5
                    let y = 2;
                    y
                }",
                |p| p.block()
            )
        );
    }

    #[test]
    fn pattern() {
        insta::assert_snapshot!(parse("ident", |p| p.pattern()));
        insta::assert_snapshot!(parse("_", |p| p.pattern()));
        insta::assert_snapshot!(parse("Color::Red", |p| p.pattern()));
        insta::assert_snapshot!(parse("10.1", |p| p.pattern()));
        insta::assert_snapshot!(parse("true", |p| p.pattern()));
        insta::assert_snapshot!(parse("(a, (b, c))", |p| p.pattern()));
        insta::assert_snapshot!(parse("(mut a, b)", |p| p.pattern()));
    }

    #[test]
    fn generic_shenanigans() {
        insta::assert_snapshot!(parse("method.call<A,B>()", |p| p.expr()));
        insta::assert_snapshot!(parse("Vec<Vec<int>>::make()", |p| p.expr()));
        insta::assert_snapshot!(parse("BegoneTurbofish<Yay, Finally> {a:b,c:d}", |p| p.expr()));
        insta::assert_snapshot!(parse("let ty = Vec<int>;", |p| p.stmt_let()));
        insta::assert_snapshot!(parse("let ty = (Vec<int>);", |p| p.stmt_let()));
        insta::assert_snapshot!(parse("let vec = Vec<int>();", |p| p.stmt_let()));
    }

    #[test]
    fn expr() {
        insta::assert_snapshot!(parse("1", |p| p.expr()));
        insta::assert_snapshot!(parse("1+1", |p| p.expr()));
        insta::assert_snapshot!(parse("1+1*3/4%3", |p| p.expr()));
        insta::assert_snapshot!(parse("1=2 or 3 and 4 == 5 != 6 < 7 + 8 * !true", |p| p.expr()));
        insta::assert_snapshot!(parse("(1)", |p| p.expr()));
        insta::assert_snapshot!(parse("1 + { 1 }", |p| p.expr()));
        insta::assert_snapshot!(parse("if !true {} else {}", |p| p.expr()));
        insta::assert_snapshot!(parse("if true {} else if VALUE { yo_mister_white }", |p| p.expr()));
        insta::assert_snapshot!(parse("\"a string\"", |p| p.expr()));
        insta::assert_snapshot!(parse("a[1](2)[3]", |p| p.expr()));
        insta::assert_snapshot!(parse("a[1] = b = c", |p| p.expr()));
        insta::assert_snapshot!(parse("sort(array, by: callback, something_else:)", |p| p.expr()));
        insta::assert_snapshot!(parse("()", |p| p.expr()));
        insta::assert_snapshot!(parse("1.abs()", |p| p.expr()));
        insta::assert_snapshot!(parse("pos[1][2].test().test.len()[0]", |p| p.expr()));
        insta::assert_snapshot!(parse("math::Vec2 { x: 1, y: 2, }", |p| p.expr()));
        insta::assert_snapshot!(parse("Vec2 {}", |p| p.expr()));
        insta::assert_snapshot!(parse("(20 as float) as int", |p| p.expr()));
        insta::assert_snapshot!(parse("generic_call<A>()", |p| p.expr()));
        insta::assert_snapshot!(parse("obj.generic_method<A>()", |p| p.expr()));
        insta::assert_snapshot!(parse("foo?.bar?.baz()", |p| p.expr()));
        insta::assert_snapshot!(parse("x is value and x !is value", |p| p.expr()));
        //this also parses as "((std::Vec::make < 1) + 2) > ()"
        insta::assert_snapshot!(parse("std::Vec<int>::make()", |p| p.expr()));
        insta::assert_snapshot!(parse("std::Vec::make<1 + 2>()", |p| p.expr()));
        insta::assert_snapshot!(parse("(1,2,3)", |p| p.expr()));
        insta::assert_snapshot!(parse("((),)", |p| p.expr()));
        insta::assert_snapshot!(parse("Foo<i32>::bar<string>()", |p| p.expr()));
        insta::assert_snapshot!(parse("for x in range(1,2) { print(x); }", |p| p.expr()));
        insta::assert_snapshot!(parse("while true { idk(); }", |p| p.expr()));
        insta::assert_snapshot!(parse("loop { panic(); }", |p| p.expr()));
        insta::assert_snapshot!("weird call", parse("5()", |p| p.expr()));
        insta::assert_snapshot!("error", parse("#", |p| p.expr()));
        insta::assert_snapshot!(
            "interpolated",
            parse(r#"$" {{ {a} + {b} }}""#, |p| p.expr())
        );
        insta::assert_snapshot!(
            "interpolated_nested",
            parse(
                r#"$"
                this_is_crazy = { $"wow! {{ {damn} }}" }
                ""#,
                |p| p.expr()
            )
        );
    }

    #[test]
    fn enum_item() {
        insta::assert_snapshot!(parse(
            "enum MyEnum {
                    V1,
                    V2 = 2,
                    V3: (int, int),
                    V4: struct Vec2 { x: float; y: float; };

                    foo: Foo;
                    bar: Bar;

                    fn test(self) -> FooBar {
                        self.foo + self.bar
                    }
        }",
            |p| p.enum_item(0)
        ));
    }

    #[test]
    fn use_item() {
        insta::assert_snapshot!(parse("use foo::bar::baz;", |p| p.use_item(0)));
        insta::assert_snapshot!(parse("use foo::{bar,baz,*,self};", |p| p.use_item(0)));
        insta::assert_snapshot!(parse("use root::test;", |p| p.use_item(0)));
        insta::assert_snapshot!(parse("use super::test;", |p| p.use_item(0)));
    }

    #[test]
    fn visibility() {
        insta::assert_snapshot!(parse(
            "
                pub mod test {
                    pub struct X {}
                    class Y { }
                    super trait Z {}
                    pub use {X,Y,Z};
                }
            ",
            |p| p.file()
        ))
    }

    #[test]
    fn trait_item() {
        insta::assert_snapshot!(parse(
            "trait MyTrait: Req1 + Req2 + Req3 {
                    required_field: int;
                    fn default_func() {}
                    fn required_func();
                }",
            |p| p.trait_item(0)
        ));
    }

    #[test]
    fn class_item() {
        insta::assert_snapshot!(parse(
            "class MyClass: Parent {
                    foo: Foo = Foo::make(1,2,3);
                    bar: Bar;
                    fn make(self) -> Self {}
                }
                ",
            |p| p.class_item(0)
        ));
    }

    #[test]
    fn struct_item() {
        insta::assert_snapshot!(parse(
            "struct MyStruct {
                    foo: Foo;
                    bar: Bar;
                    fn test(self) -> FooBar {
                        self.foo + self.bar
                    }
                }
                ",
            |p| p.struct_item(0)
        ));
        insta::assert_snapshot!(parse("struct X { a: root::a::b::c; }", |p| p.struct_item(0)));
        insta::assert_snapshot!(parse("struct Generic<A,B,C> {}", |p| p.struct_item(0)));
        insta::assert_snapshot!(parse("struct Y { value: S<int,int,int>; }", |p| p.struct_item(0)));
    }

    #[test]
    fn attribs() {
        insta::assert_snapshot!(parse("@first @second() @third(a=3,b=4, yeah)", |p| p
            .compiler_attrib_list()));
        insta::assert_snapshot!(
            "struct_attribs",
            parse("@builtin($\"{wtf}\") struct Test {}", |p| p.file())
        );
        insta::assert_snapshot!(
            "mod attribs",
            parse(
                "@builtin mod Test {
            @builtin
            fn do_stuff();
        }",
                |p| p.file()
            )
        );
    }

    #[test]
    fn numbers() {
        insta::assert_snapshot!(parse("10.10", |p| p.expr()));
        insta::assert_snapshot!(parse("1_000_000", |p| p.expr()));
    }

    #[test]
    fn weird_exprs() {
        insta::assert_snapshot!(
            "return",
            parse("return return return return return return", |p| p.expr())
        );
        insta::assert_snapshot!(
            "zombiejesus",
            parse(
                "loop {
                    while (return) {
                        if (return) {
                            return;
                        } else {
                            for _ in (return) {
                                return;
                            }
                        }
                    }
                }",
                |p| p.expr()
            )
        );
        insta::assert_snapshot!(
            "return already",
            parse(
                "loop {
                    return !!!!!!!!11111
                }",
                |p| p.expr()
            )
        );
        insta::assert_snapshot!(
            "semisemisemisemi",
            parse(
                "fn semi() {
    ;;;;;;; ;;;;;;; ;;;    ;;; ;;
    ;;      ;;      ;;;;  ;;;; ;;
    ;;;;;;; ;;;;;   ;; ;;;; ;; ;;
         ;; ;;      ;;  ;;  ;; ;;
    ;;;;;;; ;;;;;;; ;;      ;; ;;
        }",
                |p| p.item()
            )
        );
    }
}
