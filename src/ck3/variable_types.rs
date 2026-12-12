//! Persistent variables are shared across independently validated scripts. Collect
//! the expanded writes and read constraints, then check them once all workers finish.

use std::cmp::Reverse;
use std::sync::Mutex;

use crate::everything::Everything;
use crate::helpers::TigerHashMap;
use crate::report::{ErrorKey, warn};
use crate::scopes::Scopes;
use crate::token::{Loc, Token};

pub(crate) type Variable = (&'static str, &'static str);

#[derive(Debug, Default)]
struct Evidence {
    writes: Vec<(Scopes, Loc)>,
    reads: Vec<(Scopes, Loc)>,
}

#[derive(Debug, Default)]
pub(crate) struct PersistentTypes {
    variables: Mutex<TigerHashMap<Variable, Evidence>>,
    copies: Mutex<Vec<(Variable, Variable, Loc)>>,
    comparisons: Mutex<Vec<(Variable, Variable, Loc)>>,
}

impl PersistentTypes {
    pub(crate) fn write(&self, namespace: &'static str, name: &Token, scopes: Scopes) {
        if !scopes.contains(Scopes::all_but_none()) && !scopes.is_empty() {
            self.variables
                .lock()
                .unwrap()
                .entry((namespace, name.as_str()))
                .or_default()
                .writes
                .push((scopes, name.loc));
        }
    }

    pub(crate) fn copy(&self, namespace: &'static str, name: &Token, source: Variable) {
        self.copies.lock().unwrap().push((source, (namespace, name.as_str()), name.loc));
    }

    pub(crate) fn compare(&self, lhs: Variable, rhs: Variable, token: &Token) {
        self.comparisons.lock().unwrap().push((lhs, rhs, token.loc));
    }

    pub(crate) fn read(&self, variable: Variable, token: &Token, scopes: Scopes) {
        if !scopes.contains(Scopes::all_but_none()) && !scopes.intersects(Scopes::None) {
            self.variables
                .lock()
                .unwrap()
                .entry(variable)
                .or_default()
                .reads
                .push((scopes, token.loc));
        }
    }

    pub(crate) fn report(&self, data: &Everything) {
        let mut vars = self.variables.lock().unwrap();
        let copies = self.copies.lock().unwrap();
        let mut types = TigerHashMap::default();
        for (&var, evidence) in vars.iter() {
            let mut inferred = Scopes::empty();
            for &(scopes, _) in &evidence.writes {
                inferred |= scopes;
            }
            types.insert(var, inferred);
        }

        // Propagate copies to a fixed point. A cycle without a concrete write stays unknown.
        loop {
            let mut changed = false;
            for &(source, dest, _) in copies.iter() {
                if let Some(&scopes) = types.get(&source) {
                    let previous = types.entry(dest).or_insert(Scopes::empty());
                    changed |= !previous.contains(scopes);
                    *previous |= scopes;
                }
            }
            if !changed {
                break;
            }
        }
        for &(source, dest, loc) in copies.iter() {
            if let Some(&scopes) = types.get(&source)
                && !scopes.is_empty()
            {
                vars.entry(dest).or_default().writes.push((scopes, loc));
            }
        }

        // A conflict on either side of a comparison is diagnosed at the writes.
        // Don't impose the union of the conflicting types on the other operand.
        types.clear();
        for (&var, evidence) in vars.iter() {
            if let Some(scopes) = evidence.writes.iter().map(|w| w.0).reduce(|a, b| a & b) {
                types.insert(var, scopes);
            }
        }
        for &(lhs, rhs, at) in self.comparisons.lock().unwrap().iter() {
            if let Some(&expected) = types.get(&rhs)
                && !expected.is_empty()
            {
                vars.entry(lhs).or_default().reads.push((expected, at));
            }
        }

        for (&(namespace, name), evidence) in vars.iter_mut() {
            let registry = if namespace == "global_var:" {
                &data.global_scopes
            } else {
                &data.variable_scopes
            };
            if let Some(&inferred) = types.get(&(namespace, name)) {
                evidence.check(namespace, name, registry.known_scopes(name), inferred);
            }
        }
    }
}

impl Evidence {
    fn check(&mut self, namespace: &str, name: &str, configured: Option<Scopes>, inferred: Scopes) {
        // Prefer a mod write over a parent write and break ties by source position.
        self.writes.sort_unstable_by_key(|&(s, loc)| (Reverse(loc.kind), loc, s.bits()));
        if let Some(configured) = configured {
            if let Some(&(s, loc)) = self.writes.iter().find(|(s, _)| !configured.intersects(*s)) {
                warn(ErrorKey::Scopes).weak()
                    .msg(format!("{namespace}{name} was configured to be {configured} but scope seems to be {s}"))
                    .loc(loc).push();
            }
            return;
        }

        if inferred.is_empty() {
            // Overlapping sets can have an empty joint intersection. Only cite
            // two writes when they are themselves incompatible.
            for &(s, origin) in &self.writes {
                if let Some(&(other, at)) =
                    self.writes.iter().find(|(other, _)| !s.intersects(*other))
                {
                    warn(ErrorKey::Scopes)
                        .weak()
                        .msg(format!(
                            "{namespace}{name} has conflicting writes of type {s} and {other}"
                        ))
                        .loc_msg(origin, format!("writes {s}"))
                        .loc_msg(at, format!("writes {other}"))
                        .push();
                    break;
                }
            }
            return;
        }
        let (first, loc) = self.writes[0];
        for &(expected, at) in &self.reads {
            if !inferred.intersects(expected) {
                warn(ErrorKey::Scopes)
                    .msg(format!("{namespace}{name} is {inferred} but expected {expected}"))
                    .loc(at)
                    .loc_msg(loc, format!("writes {first}"))
                    .push();
            }
        }
    }
}
