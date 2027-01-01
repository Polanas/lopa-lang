use std::marker::PhantomData;

use crate::{
    common::{BinaryOpKind, LitKind, PathSegmentIdent, UnaryOpKind},
    hir,
    syntax::{Children, Node, NodeId, Syntax},
};

trait NodeWrapper {
    const KIND: u16;
}

pub trait NodeExt<'a> {
    fn kind(&self) -> Syntax;
    fn text(&self, source: &'a str) -> &'a str;
}

impl<'a> NodeExt<'a> for Node<'a> {
    fn kind(&self) -> Syntax {
        unsafe { std::mem::transmute::<u16, Syntax>(self.value()) }
    }

    fn text(&self, source: &'a str) -> &'a str {
        &source[self.range()]
    }
}

pub struct AstChildren<'a, N: AstNode<'a>> {
    inner: Children<'a>,
    phantom: PhantomData<N>,
}

impl<'a, N: AstNode<'a>> AstChildren<'a, N> {
    fn new(node: Node<'a>) -> Self {
        Self {
            inner: node.children(),
            phantom: PhantomData,
        }
    }
}

impl<'a, N: AstNode<'a>> Iterator for AstChildren<'a, N> {
    type Item = N;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.find_map(N::cast)
    }
}

pub trait AstNode<'a> {
    fn cast(node: Node<'a>) -> Option<Self>
    where
        Self: Sized;
    fn syntax(&self) -> &Node<'a>;
    fn id(&self) -> NodeId;

    fn child<N: AstNode<'a>>(&self) -> Option<N> {
        self.syntax().children().find_map(N::cast)
    }
    fn children<N: AstNode<'a>>(&self) -> AstChildren<'a, N> {
        AstChildren::new(*self.syntax())
    }
    fn token(&self, kind: Syntax) -> Option<Node<'a>> {
        self.syntax().children().find(|n| n.value() == kind.into())
    }
}

pub trait HasCompilerAttribs<'a>: AstNode<'a> {
    fn attribs(&self) -> Option<CompilerAttribList<'a>> {
        let attribs = self
            .syntax()
            .parent()?
            .children()
            .rev()
            .skip_while(|n| n.id() != self.id())
            .skip(1);
        for attribs in attribs {
            match attribs.kind() {
                Syntax::COMPILER_ATTRIB_LIST => return CompilerAttribList::cast(attribs),
                Syntax::WHITESPACE | Syntax::VISIBILITY => {
                    continue;
                }
                _ => return None,
            }
        }
        None
    }
}

impl<'a, T: AstNode<'a>> HasCompilerAttribs<'a> for T {}

macro_rules! structs {
    (
      $(
          $kind:ident = $name:ident $([$trait:tt])?
          { $($impl:tt)* } $(,)?
      ),*
    ) => {
        $(
            #[derive(Clone, Copy, Debug)]
            pub struct $name<'a>(pub Node<'a>);

            impl<'a> $name<'a> {
                struct_impl!($($impl)*);
            }

            impl NodeWrapper for $name<'_> {
                const KIND: u16 = Syntax::$kind as u16;
            }

            $(impl $trait for $name{})*

            impl<'a> AstNode<'a> for $name<'a> {
                fn cast(node: Node<'a>) -> Option<Self>
                where
                    Self: Sized {
                    if node.value() == Syntax::$kind.into() {
                        Some(Self(node))
                    } else {
                        None
                    }
                }
                fn syntax(&self) -> &Node<'a> {
                    &self.0
                }
                fn id(&self) -> NodeId {
                    self.0.id()
                }
            }
        )*
    };
}

macro_rules! struct_impl {
    () => {};
    //regular child, any
    ($field:ident: $ast:ident, $($tt:tt)*) => {
        pub fn $field(&self) -> Option<$ast<'a>> {
            self.child()
        }
        struct_impl!($($tt)*);
    };
    //child with an offset
    ($field:ident[$k:tt]: $ast:ident, $($tt:tt)*) => {
        pub fn $field(&self) -> Option<$ast<'a>> { self.children().nth($k) }
        struct_impl!($($tt)*);
    };
    //list of children
    ($field:ident: [$ast:ident], $($tt:tt)*) => {
        pub fn $field(&self) -> AstChildren<'a, $ast<'a>> {
            self.children()
        }
        struct_impl!($($tt)*);
    };
    //token
    ($field:ident: T![$tok:tt], $($tt:tt)*) => {

        pub fn $field(&self) -> Option<Node<'a>> {
            self.token(T![$tok])
        }
        struct_impl!($($tt)*);
    };
    //token with an offset
    ($field:ident[$k:tt]: T![$tok:tt], $($tt:tt)*) => {

        pub fn $field(&self) -> Option<Node<'a>> {
            self.syntax().children().filter(|n| n.is_empty()).nth($k)
        }
        struct_impl!($($tt)*);
    };
    ($($item:item)*) => {
        $($item)*
    }
}

macro_rules! enums_cast {
    (@match $node:ident, { $($acc:tt)* }, enum $variant:ident, $($tail:tt)*) => {
        enums_cast!(
            @match
            $node,
            {
                $($acc)*
                _ if let Some(node) = $variant::cast($node) => Some(Self::$variant(node)),

            },
            $($tail)*
        )
    };
    (@match $node:ident, { $($acc:tt)* }, $variant:ident, $($tail:tt)*) => {
        enums_cast!(
            @match
            $node,
            {
                $($acc)*
                <$variant as NodeWrapper>::KIND => Some(Self::$variant($variant($node))),

            },
            $($tail)*
        )
    };
    (@match $node:ident, {$($acc:tt)*},) => {
        match $node.value() {
            $($acc)*
            _ => None,
        }
    };
    ($node:ident, $($input:tt)*) => {
        enums_cast!(
            @match
            $node,
            { },
            $($input)*,
        )
    };
}

macro_rules! enums {
    (
        $(
            $name:ident {
                $(
                    $variant:ident $(: $enum:ident)?
                ),* $(,)?
            }
        ),* $(,)?
    ) => {
        $(
            #[allow(clippy::enum_variant_names)]
            #[derive(Clone, Copy, Debug)]
            pub enum $name<'a> {
                $($variant($variant<'a>),)*
            }

            impl<'a> AstNode<'a> for $name<'a> {
                fn cast(node: Node<'a>) -> Option<Self>
                where
                    Self: Sized {
                        enums_cast!(node, $($($enum)? $variant),*)
                }
                fn syntax(&self) -> &Node<'a> {
                    match self {
                        $(Self::$variant(e) => e.syntax()),*
                    }
                }
                fn id(&self) -> NodeId {
                    match self {
                        $(Self::$variant(e) => e.id()),*
                    }
                }
            }
        )*
    };
}

structs! {
    FILE = File {
        items: [Item],
    },
    MOD_ITEM = ModItem {
        visibility: Visibility,
        mod_token: T![mod],
        name: Name,
        semi: T![;],
        items: [Item],
    },
    IMPL_ITEM = ImplItem {
        impl_token: T![impl],
        generics: Generics,
        first_type[0]: TypeExpr,
        for_token: T![for],
        second_type[1]: TypeExpr,
        members: [ImplMember],
    },
    USE_ITEM = UseItem {
        visibility: Visibility,
        use_keyword: T![use],
        use_tree: UseTree,
    },
    USE_SUPER_PATH = UseSuperPath {
        super_token: T![super],
        use_tree: UseTree,
    },
    USE_ROOT_PATH = UseRootPath {
        root_token: T![root],
        use_tree: UseTree,
    },
    USE_SELF_NAME = UseSelf {
        self_token: T![self],
    },
    USE_PATH = UsePath {
        name: Name,
        use_tree: UseTree,
    },
    USE_NAME = UseName {
        name: Name,
    },
    USE_GLOBAL = UseGlobal {
        star_keyword: T![*],
    },
    USE_TREE_LIST = UseTreeList {
        left_brace_token: T!["{"],
        elements: [UseTree],
        right_brace_token: T!["}"],
    },
    MEMBER = Member {
        kind: MemberKind,
    },
    IMPL_MEMBER_ITEM = ImplMember {
        kind: ImplMemberKind,
    },
    ENUM_ITEM = EnumItem {
        visibility: Visibility,
        enum_token: T![enum],
        name: Name,
        generics: Generics,
        left_brace_token: T!["{"],
        enum_fields: [Variant],
        members: [Member],
        right_brace_token: T!["}"],
    },
    TRAIT_ITEM = TraitItem {
        visibility: Visibility,
        trait_token: T![trait],
        name: Name,
        generics: Generics,
        colon_token: T![:],
        parents: [Parent],
        left_brace_token: T!["{"],
        members: [Member],
        right_brace_token: T!["}"],
    },
    CLASS_ITEM = ClassItem {
        visibility: Visibility,
        class_token: T![class],
        name: Name,
        generics: Generics,
        colon_token: T![:],
        parent: Parent,
        left_brace_token: T!["{"],
        members: [Member],
        right_brace_token: T!["}"],

    },
    STRUCT_ITEM = StructItem {
        visibility: Visibility,
        struct_token: T![struct],
        name: Name,
        generics: Generics,
        left_brace_token: T!["{"],
        members: [Member],
        right_brace_token: T!["}"],
    },
    PARENT = Parent {
        path: Path,
    },
    VARIANT = Variant {
        name: Name,
        colon_token: T![:],
        ty: ItemTypeExpr,
        eq_token: T![=],
        value: Expr,
    },
    FIELD = Field {
        visibility: Visibility,
        name: Name,
        colon_token: T![:],
        ty: ItemTypeExpr,
        eq_token: T![=],
        default_value: Expr,
    },
    VISIBILITY = Visibility {
        super_token: T![super],
        pub_token: T![pub],

        pub fn visibility(&self) -> hir::Visibility {
            self.syntax().children().next().map(|node| {
                match node.kind() {
                    T![super] => hir::Visibility::Super,
                    T![pub] => hir::Visibility::Public,
                    _ => hir::Visibility::Private
                }
            }).unwrap_or_else(|| hir::Visibility::Private)
        }
    },
    FN_ITEM = FnItem {
        visibility: Visibility,
        fn_token: T![fn],
        name: Name,
        generics: Generics,
        params: ParamList,
        output: ReturnType,
        semi_token: T![;],
        body: BlockExpr,
    },
    GENERIC_ARGUMENTS = GenericArgs {
        types: [TypeExpr],
    },
    GENERICS = Generics {
        params: [TypeParam],
    },
    TYPE_PARAM = TypeParam {
        name: Name,
        colon_token: T![:],
        bounds: [TypeExpr],
    },
    RETURN_TYPE = ReturnType {
        arrow_token: T![->],
        ty: TypeExpr,
    },
    PARAM_LIST = ParamList {
        left_paren_token: T!["("],
        params: [FnParam],
        right_paren_token: T![")"],
    },
    PARAM = FnParam {
        self_token: T![self],
        pattern: Pattern,
        colon_token: T![:],
        type_expr: TypeExpr,
        eq_token: T![=],
        default_value: Expr,
    },
    EXPR_STMT = ExprStmt {
        expr: Expr,
        semi_token: T![;],
    },
    LET_STMT = LetStmt {
        let_token: T![let],
        pattern: Pattern,
        colon_token: T![:],
        ty: TypeExpr,
        eq_token: T![=],
        expr: Expr,
        semi: T![;],
    },
    NAME_PAT = NamePattern {
        mut_token: T![mut],
        name: Name,
    },
    PATH_PAT = PathPattern {
        mut_token: T![mut],
        path: Path,
    },
    WILDCARD_PAT = WildcardPattern {
        wildcard_token: T![_],
    },
    PAREN_PAT = ParenPattern {
        left_paren_token: T!["("],
        pattern: Pattern,
        right_paren_token: T![")"],

    },
    INTERPOLATED_STRING_EXPR = InterpolatedStringExpr {
        parts: [InterpolatedStringPart],
    },
    STRING = String {
        pub fn text(&self, source: &'a str) -> &'a str {
            &source[self.0.range()]
        }
    },
    TUPLE_PAT = TuplePattern {
        patterns: [Pattern],
    },
    TUPLE_TYPE = TupleType {
        types: [TypeExpr],
    },
    NILABLE_TYPE = NilableType {
        ty: TypeExpr,
        mark_token: T![?],
    },
    UNIT_TYPE = UnitType {
        left_paren_token: T!["("],
        right_paren_token: T![")"],
    },
    FN_TYPE = FnType {
        fn_keyword: T![fn],
        param_list: FnTypeParamList,
        output: ReturnType,
    },
    FN_TYPE_PARAM_LIST = FnTypeParamList {
        left_paren_token: T!["("],
        params: [FnTypeParam],
        right_paren_token: T![")"],
    },
    FN_TYPE_PARAM = FnTypeParam {
        name: Name,
        colon_token: T![:],
        ty: TypeExpr,
    },
    PATH_TYPE = PathType {
        path: Path,
    },
    DYN_TYPE = DynType {
        dyn_keyword: T![dyn],
        bounds: [TypeExpr],
    },
    PAREN_TYPE = ParenType {
        left_paren_token: T!["("],
        type_expr: TypeExpr,
        right_paren_token: T![")"],
    },
    SELF_TYPE = SelfType {
        self_token: T![Self],
    },
    TUPLE_EXPR = TupleExpr {
        exprs: [Expr],
    },
    UNARY_EXPR = UnaryExpr {
        expr: Expr,

        pub fn op_token(&self) -> Option<Node<'a>> {
            self.op_details().map(|t| t.0)
        }

        pub fn op_kind(&self) -> Option<UnaryOpKind> {
            self.op_details().map(|t| t.1)
        }

        pub fn op_details(&self) -> Option<(Node<'a>, UnaryOpKind)> {
            self.syntax().children().find_map(|node| {
                let op = match node.kind() {
                    T![-] => UnaryOpKind::Neg,
                    T![!] => UnaryOpKind::Not,
                    _ => return None,
                };
                Some((node, op))
            })
        }
    },
    IS_EXPR = IsExpr {
        expr: Expr,
        is_token: T![is],
        pat: Pattern,
    },
    IS_NOT_EXPR = IsNotExpr {
        expr: Expr,
        is_token: T![is_not],
        pat: Pattern,
    },
    AS_EXPR = AsExpr {
        expr: Expr,
        as_token: T![as],
        type_expr: TypeExpr,
    },
    UNIT_EXPR = UnitExpr {
    },
    PATH_EXPR = PathExpr {
        path: Path,
    },
    BINARY_EXPR = BinaryExpr {
        lhs: Expr,
        rhs[1]: Expr,

        pub fn op_token(&self) -> Option<Node<'a>> {
            self.op_details().map(|t| t.0)
        }

        pub fn op_kind(&self) -> Option<BinaryOpKind> {
            self.op_details().map(|t| t.1)
        }

        pub fn op_details(&self) -> Option<(Node<'a>, BinaryOpKind)> {
            self.syntax().children().find_map(|node| {
                let op = match node.kind() {
                    T![+] => BinaryOpKind::Add,
                    T![*] => BinaryOpKind::Mul,
                    T![/] => BinaryOpKind::Div,
                    T![%] => BinaryOpKind::Rem,
                    T![or] => BinaryOpKind::Or,
                    // T![] => BinaryOpKind::Shl,
                    // T![] => BinaryOpKind::Shr,
                    // T![] => BinaryOpKind::BitXor,
                    // T![] => BinaryOpKind::BitAnd,
                    T![-] => BinaryOpKind::Sub,
                    T![>] => BinaryOpKind::Greater,
                    T![>=] => BinaryOpKind::GreaterEqual,
                    T![<] => BinaryOpKind::Less,
                    T![<=] => BinaryOpKind::LessEqual,
                    T![!=] => BinaryOpKind::NotEqual,
                    T![==] => BinaryOpKind::Equal,
                    T![and] => BinaryOpKind::And,
                    T![|] => BinaryOpKind::BitOr,
                    T![+=] => BinaryOpKind::AddAssign,
                    T![-=] => BinaryOpKind::SubAssign,
                    T![=] => BinaryOpKind::Equal,
                    T![*=] => BinaryOpKind::MulAssign,
                    T![/=] => BinaryOpKind::DivAssign,
                    T![%=] => BinaryOpKind::RemAssign,
                    // T![] => BinaryOpKind::BitXorAssign,
                    // T![] => BinaryOpKind::BitAndAssign,
                    // T![] => BinaryOpKind::BitOrAssign,
                    // T![] => BinaryOpKind::ShlAssign,
                    // T![] => BinaryOpKind::ShrAssign,
                    _ => return None,
                };
                Some((node, op))
            })
        }
    },
    CLOSURE_EXPR = ClosureExpr {
        bar_left_token: T![|],
        params: ClosureParamList,
        bar_right_token[1]: T![|],
        return_type: ReturnType,
        body: Expr,
    },
    CLOSURE_PARAM_LIST = ClosureParamList {
        params: [ClosureParam],
    },
    CLOSURE_PARAM = ClosureParam {
        pattern: Pattern,
        colon_token: T![:],
        ty: TypeExpr,
    },
    RETURN_EXPR = ReturnExpr {
        return_token: T![return],
        expr: Expr,
    },
    INDEX_EXPR = IndexExpr {
        base: Expr,
        left_bracket_token: T!["["],
        index[1]: Expr,
        right_bracket_token: T!["]"],
    },
    ARG = Arg {
        label: Name,
        colon_token: T![:],
        value: Expr,
    },
    CALL_EXPR = CallExpr {
        func: Expr,
        left_paren_token: T!["("],
        args: [Arg],
        right_paren_token: T![")"],
    },
    PAREN_EXPR = ParenExpr {
        left_paren_token: T!["("],
        expr: Expr,
        right_paren_token: T![")"],
    },
    BLOCK_EXPR = BlockExpr {
        left_curly: T!["{"],
        stmts: [Stmt],
        right_curly: T!["}"],
    },
    LOOP_EXPR = LoopExpr {
        loop_token: T![loop],
        block: Expr,
    },
    WHILE_EXPR = WhileExpr {
        while_token: T![while],
        cond[0]: Expr,
        block[1]: Expr,
    },
    FOR_EXPR = ForExpr {
        for_token: T![for],
        pat: Pattern,
        in_token: T![in],
        iter: Expr,
        block[1]: Expr,
    },
    IF_EXPR = IfExpr {
        if_token: T![if],
        if_condition[0]: Expr,
        if_branch[1]: Expr,
        else_token: T![else],
        else_branch[2]: Expr,
        else_if_expr: IfExpr,
    },
    SELF_EXPR = SelfExpr {
        self_token: T![self],
    },
    FIELD_EXPR = FieldExpr {
        expr: Expr,
        dot_token: T![.],
        name: Name,
    },
    SAFE_FIELD_EXPR = SafeFieldExpr {
        field_expr: FieldExpr,
    },
    METHOD_EXPR = MethodExpr {
        expr: Expr,
        dot_token: T![.],
        name: Name,
        generic_args: GenericArgs,
        left_paren_token: T!["("],
        args: [Arg],
        right_paren_token: T![")"],

    },
    SAFE_METHOD_EXPR = SafeMethodExpr {
        method_expr: MethodExpr,
    },
    RECORD_EXPR = RecordExpr {
        path: Path,
        left_brace_token: T!["{"],
        fields_list: [RecordField],
        right_brace_token: T!["}"],
    },
    RECORD_FIELD = RecordField {
        name: Name,
        colon_token: T![:],
        expr: Expr,
    },
    LIT_EXPR = LitExpr {
        pub fn token(&self) -> Option<Node<'a>> {
            self.syntax().children().find(|n|n.is_empty())
        }

        pub fn kind(&self, source: &'a str) -> Option<LitKind> {
            let token = self.token()?;
            let text = token.text(source);
            Some(match token.kind() {
                Syntax::INT => LitKind::Int(text),
                Syntax::FLOAT => LitKind::Float(text),
                Syntax::STRING => LitKind::String(text),
                T![nil] => LitKind::Nil,
                T![true] | T![false] => LitKind::Bool(text),
                _ => return None,
            })
        }
    },
    PATH = Path {
        segments: [PathSegment],
    },
    PATH_SEGMENT = PathSegment {
        generic_args: GenericArgs,

        pub fn ident(&self, source: &'a str) -> Option<PathSegmentIdent<'a>> {
            self.0.children().filter(|node| node.is_empty()).filter_map(|node| match node.kind() {
                T![super] => Some(PathSegmentIdent::Super),
                T![root] => Some(PathSegmentIdent::Root),
                T![self] => Some(PathSegmentIdent::Slf),
                T![ident] => Some(PathSegmentIdent::Symbol(&source[node.range()])),
                _ => None
            }).next()
        }

    },
    COMPILER_ATTRIB_LIST = CompilerAttribList {
        attribs: [CompilerAttrib],
    },
    COMPILER_ATTRIB = CompilerAttrib {
        at_token: T![@],
        name: Name,
        left_paren_token: T!["("],
        items: [CompilerAttribItem],
        right_paren_token: T![")"],
    },
    COMPILER_ATTRIB_ITEM = CompilerAttribItem {
        lhs[0]: Expr,
        eq_token: T![=],
        rhs[1]: Expr,
    },
    NAME = Name {
        ident: T![ident],

        pub fn text(&self, source: &'a str) -> Option<&'a str> {
            self.ident().map(|t| &source[t.range()])
        }
    },
}

enums! {
    Item {
        FnItem,
        ModItem,
        ImplItem,
        StructItem,
        EnumItem,
        UseItem,
        ClassItem,
        TraitItem,
    },
    Stmt {
        LetStmt,
        ExprStmt,
    },
    Expr {
        AsExpr,
        IsExpr,
        IsNotExpr,
        SelfExpr,
        ClosureExpr,
        FieldExpr,
        MethodExpr,
        RecordExpr,
        UnitExpr,
        PathExpr,
        BinaryExpr,
        UnaryExpr,
        BlockExpr,
        IndexExpr,
        CallExpr,
        ParenExpr,
        ReturnExpr,
        LitExpr,
        IfExpr,
        TupleExpr,
        InterpolatedStringExpr,
    },
    UseTree {
        UseRootPath,
        UseSuperPath,
        UseSelf,
        UsePath,
        UseName,
        UseGlobal,
        UseTreeList,
    },
    //After modifying, don't forget to also change Syntax::is_member
    MemberKind {
        Field,
        FnItem,
        Variant,
    },
    ImplMemberKind {
        FnItem,
    },
    Pattern {
        NamePattern,
        PathPattern,
        WildcardPattern,
        ParenPattern,
        TuplePattern,
    },
    ItemTypeExpr {
        StructItem,
        EnumItem,
        ClassItem,
        TypeExpr: enum,
    },
    TypeExpr {
        TupleType,
        ParenType,
        PathType,
        NilableType,
        UnitType,
        FnType,
        SelfType,
    },
    InterpolatedStringPart {
        String,
        Expr: enum,
    },
}

#[cfg(test)]
mod test {
    use crate::syntax::parser::parse;

    use super::*;

    trait AstTest {
        fn should_eq(&self, source: &str, expect: &str);
    }

    impl<'a> AstTest for Node<'a> {
        #[track_caller]
        fn should_eq(&self, source: &str, expect: &str) {
            assert_eq!(&source[self.range()], expect);
        }
    }

    #[track_caller]
    fn first<'a, N: AstNode<'a>>(tree: &'a syntree::Tree<u16, syntree::FlavorDefault>) -> N {
        tree.walk().find_map(N::cast).unwrap()
    }

    #[test]
    fn safe_field_expr() {
        let source = "fn main() { a?.b }";
        let tree = parse(source).0;
        first::<SafeFieldExpr>(&tree)
            .field_expr()
            .unwrap()
            .syntax()
            .should_eq(source, "a?.b");
    }

    #[test]
    fn visibility() {
        let source = "pub fn main(){}";
        let tree = parse(source).0;
        first::<FnItem>(&tree)
            .visibility()
            .unwrap()
            .syntax()
            .should_eq(source, "pub");
    }

    #[test]
    fn if_expr() {
        let source = "fn main() { if {true} {10} }";
        let tree = parse(source).0;
        let expr = first::<IfExpr>(&tree);
        expr.if_condition()
            .unwrap()
            .syntax()
            .should_eq(source, "{true}");
        expr.if_branch().unwrap().syntax().should_eq(source, "{10}");
    }
}
