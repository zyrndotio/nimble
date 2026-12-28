//! Semantic types and the unification used for local type inference.

/// Largest type, counted in nodes, that the checker will build. This also bounds
/// the recursion of every traversal below.
const MAX_TYPE_SIZE: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Integer,
    Float,
    Boolean,
    Text,
    Character,
    Unit,
    List(Box<Ty>),
    Array(Box<Ty>, u64),
    Map(Box<Ty>, Box<Ty>),
    Range(Box<Ty>),
    Ref {
        mutable: bool,
        inner: Box<Ty>,
    },
    /// Index into the type table, plus generic arguments.
    Named(usize, Vec<Ty>),
    /// A generic parameter, seen from inside its declaration.
    Param(String),
    /// Not yet inferred.
    Var(usize),
    /// The result of an earlier error. Compatible with everything, so that one
    /// mistake is reported only once.
    Error,
}

impl Ty {
    fn children(&self) -> Vec<&Ty> {
        match self {
            Ty::List(a) | Ty::Array(a, _) | Ty::Range(a) | Ty::Ref { inner: a, .. } => vec![a],
            Ty::Map(k, v) => vec![k, v],
            Ty::Named(_, args) => args.iter().collect(),
            _ => Vec::new(),
        }
    }

    fn map(&self, f: &mut impl FnMut(&Ty) -> Ty) -> Ty {
        match self {
            Ty::List(a) => Ty::List(Box::new(f(a))),
            Ty::Array(a, n) => Ty::Array(Box::new(f(a)), *n),
            Ty::Range(a) => Ty::Range(Box::new(f(a))),
            Ty::Ref { mutable, inner } => Ty::Ref {
                mutable: *mutable,
                inner: Box::new(f(inner)),
            },
            Ty::Map(k, v) => {
                let k = f(k);
                Ty::Map(Box::new(k), Box::new(f(v)))
            }
            Ty::Named(id, args) => Ty::Named(*id, args.iter().map(f).collect()),
            other => other.clone(),
        }
    }

    /// Replaces generic parameters; names missing from `map` are kept.
    pub fn substitute(&self, map: &[(String, Ty)]) -> Ty {
        match self {
            Ty::Param(name) => map
                .iter()
                .find(|(n, _)| n == name)
                .map_or_else(|| self.clone(), |(_, t)| t.clone()),
            other => other.map(&mut |t| t.substitute(map)),
        }
    }
}

#[derive(Default)]
pub struct Infer {
    vars: Vec<Option<Ty>>,
    /// Variables bound by the unification in progress, for rollback.
    trail: Vec<usize>,
}

impl Infer {
    pub fn fresh(&mut self) -> Ty {
        self.vars.push(None);
        Ty::Var(self.vars.len() - 1)
    }

    /// Follows variable bindings at the top level only.
    pub fn shallow(&self, ty: &Ty) -> Ty {
        let mut ty = ty;
        while let Ty::Var(v) = ty {
            match &self.vars[*v] {
                Some(bound) => ty = bound,
                None => break,
            }
        }
        ty.clone()
    }

    /// Substitutes all bindings, or `None` if the type is too large.
    pub fn try_resolve(&self, ty: &Ty) -> Option<Ty> {
        fn go(infer: &Infer, ty: &Ty, budget: &mut usize) -> Option<Ty> {
            *budget = budget.checked_sub(1)?;
            let mut fits = true;
            let out = infer.shallow(ty).map(&mut |child| {
                go(infer, child, budget).unwrap_or_else(|| {
                    fits = false;
                    Ty::Error
                })
            });
            fits.then_some(out)
        }
        go(self, ty, &mut { MAX_TYPE_SIZE })
    }

    pub fn resolve(&self, ty: &Ty) -> Ty {
        self.try_resolve(ty).unwrap_or(Ty::Error)
    }

    /// Makes two types equal, or leaves every binding untouched and returns false.
    pub fn unify(&mut self, a: &Ty, b: &Ty) -> bool {
        self.trail.clear();
        let ok = self.unify_at(a, b, 0);
        if !ok {
            for v in self.trail.drain(..) {
                self.vars[v] = None;
            }
        }
        ok
    }

    fn unify_at(&mut self, a: &Ty, b: &Ty, depth: usize) -> bool {
        if depth > MAX_TYPE_SIZE {
            return false;
        }
        match (self.shallow(a), self.shallow(b)) {
            (Ty::Var(x), Ty::Var(y)) if x == y => true,
            (Ty::Var(v), other) | (other, Ty::Var(v)) => {
                // Rejects self-referential types such as `T = List<T>`.
                if self.occurs(v, &other) {
                    return false;
                }
                self.vars[v] = Some(other);
                self.trail.push(v);
                true
            }
            (Ty::Error, other) | (other, Ty::Error) => {
                self.poison(&other);
                true
            }
            (a, b) => {
                let same_shape = match (&a, &b) {
                    (Ty::List(_), Ty::List(_))
                    | (Ty::Map(..), Ty::Map(..))
                    | (Ty::Range(_), Ty::Range(_)) => true,
                    (Ty::Array(_, n), Ty::Array(_, m)) => n == m,
                    (Ty::Ref { mutable: x, .. }, Ty::Ref { mutable: y, .. }) => x == y,
                    (Ty::Named(i, _), Ty::Named(j, _)) => i == j,
                    _ => return a == b,
                };
                let (left, right) = (a.children(), b.children());
                same_shape
                    && left.len() == right.len()
                    && left
                        .iter()
                        .zip(right)
                        .all(|(x, y)| self.unify_at(x, y, depth + 1))
            }
        }
    }

    fn occurs(&self, var: usize, ty: &Ty) -> bool {
        match self.try_resolve(ty) {
            Some(t) => {
                fn has(t: &Ty, var: usize) -> bool {
                    *t == Ty::Var(var) || t.children().iter().any(|c| has(c, var))
                }
                has(&t, var)
            }
            None => true,
        }
    }

    /// Marks every unknown part of `ty` as erroneous, silencing follow-on errors.
    pub fn poison(&mut self, ty: &Ty) {
        let resolved = self.resolve(ty);
        let mut pending = vec![&resolved];
        while let Some(t) = pending.pop() {
            if let Ty::Var(v) = t {
                self.vars[*v] = Some(Ty::Error);
                self.trail.push(*v);
            }
            pending.extend(t.children());
        }
    }

    pub fn is_known(&self, ty: &Ty) -> bool {
        fn known(t: &Ty) -> bool {
            !matches!(t, Ty::Var(_)) && t.children().into_iter().all(known)
        }
        known(&self.resolve(ty))
    }
}
