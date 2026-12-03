//! Check a named script value's modifier reads at its evaluation sites. The read
//! requires a character, but cannot establish the type of its caller's object.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use super::{Reason, ScopeContext, ScopeEntry};
use crate::ck3::optional_variables::Receiver;
use crate::everything::Everything;
use crate::macros::MACRO_MAP;
use crate::report::{ErrorKey, Severity, report};
use crate::scopes::Scopes;
use crate::token::{Loc, Token};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Binding {
    This,
    Root,
    Named(&'static str),
}

#[derive(Clone, Debug)]
enum Step {
    Read(Loc, &'static str),
    Call(Loc, Arc<Vec<Step>>),
}

type Argument = (Receiver, Scopes, Loc);

#[derive(Clone, Debug, Default)]
pub(crate) struct ReadContext {
    pub(crate) in_value: bool,
    pub(crate) argument: Option<Argument>,
    // Cached callees share their paths. Only a conflicting evaluation expands them.
    pending: BTreeMap<Binding, Arc<Vec<Step>>>,
}

impl ScopeContext {
    /// Keep the effect's input contract for its numeric operand. A variable's
    /// inferred type elsewhere may be ambiguous even for an artifact-only effect.
    pub(crate) fn modifier_argument_scope(
        &mut self,
        scopes: Scopes,
        key: &Token,
    ) -> Option<Argument> {
        let receiver = self.variable_receiver();
        let argument = (receiver != Receiver::Unknown
            && scopes.bits().count_ones() == 1
            && scopes != Scopes::None)
            .then_some((receiver, scopes, key.loc));
        std::mem::replace(&mut self.modifier_reads.argument, argument)
    }

    fn input_binding(&self) -> Option<Binding> {
        match self.variable_receiver() {
            Receiver::Input => Some(Binding::This),
            Receiver::Root => Some(Binding::Root),
            Receiver::Named(idx) => self.named_binding(idx),
            _ => None,
        }
    }

    fn named_binding(&self, mut idx: usize) -> Option<Binding> {
        loop {
            match self.named[idx] {
                ScopeEntry::Rootref => return Some(Binding::Root),
                ScopeEntry::Named(next) => idx = next,
                _ => {
                    self.is_input[idx].as_ref()?;
                    return self
                        .scope_names
                        .iter()
                        .find_map(|(&name, &(i, _))| (i == idx).then_some(Binding::Named(name)));
                }
            }
        }
    }

    pub(crate) fn defer_modifier_read(&mut self, token: &Token) -> bool {
        if !self.modifier_reads.in_value || self.no_warn {
            return false;
        }
        let Some(binding) = self.input_binding() else { return false };
        let reads = self.modifier_reads.pending.entry(binding).or_default();
        Arc::make_mut(reads).push(Step::Read(token.loc, self.source.as_str()));
        true
    }

    fn modifier_evidence(&self, binding: Binding, data: &Everything) -> Option<Evidence> {
        let (scopes, reason) = match binding {
            Binding::This => {
                let actual = self.scopes_reason(data);
                if let Some((receiver, scopes, site)) = self.modifier_reads.argument
                    && receiver == self.variable_receiver()
                    && actual.0.intersects(scopes)
                {
                    return Some(Evidence { scopes, site, certain: true });
                }
                actual
            }
            Binding::Root => self.resolve_root(),
            Binding::Named(name) => self.resolve_named(self.scope_names.get(name)?.0, data),
        };
        Some(Evidence {
            scopes,
            site: reason.token().loc,
            certain: matches!(reason, Reason::Builtin(_)) && scopes.bits().count_ones() == 1,
        })
    }

    pub(super) fn check_modifier_calls(&mut self, other: &Self, key: &Token, data: &Everything) {
        for (&binding, steps) in &other.modifier_reads.pending {
            let actual = self.modifier_evidence(binding, data);
            if actual.is_some_and(|e| e.scopes == Scopes::Character) {
                continue;
            }
            // A later statement in the callee can establish its input type too.
            let conflict = actual
                .into_iter()
                .chain(other.modifier_evidence(binding, data))
                .find(|e| !e.scopes.intersects(Scopes::Character));
            if let Some(evidence) = conflict {
                let mut calls = Vec::new();
                if key.loc != other.source.loc {
                    calls.push(key.loc);
                }
                data.script_values.modifier_diagnostics.collect(steps, &mut calls, evidence);
                continue;
            }
            let receiver = match binding {
                Binding::This => self.input_binding(),
                Binding::Root => Some(Binding::Root),
                Binding::Named(name) => match self.scope_names.get(name) {
                    Some(&(idx, _)) => self.named_binding(idx),
                    None => Some(binding),
                },
            };
            if let Some(receiver) = receiver
                && key.loc != other.source.loc
            {
                let pending = self.modifier_reads.pending.entry(receiver).or_default();
                Arc::make_mut(pending).push(Step::Call(key.loc, Arc::clone(steps)));
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Evidence {
    scopes: Scopes,
    site: Loc,
    certain: bool,
}

#[derive(Debug)]
struct Finding {
    value: &'static str,
    scopes: Scopes,
    certain: bool,
    chains: BTreeSet<Vec<Loc>>,
    evidence: BTreeSet<Loc>,
}

#[derive(Debug, Default)]
pub(crate) struct Diagnostics(Mutex<BTreeMap<Loc, Finding>>);

impl Diagnostics {
    fn collect(&self, steps: &[Step], calls: &mut Vec<Loc>, evidence: Evidence) {
        for step in steps {
            match step {
                Step::Call(site, nested) => {
                    calls.push(*site);
                    self.collect(nested, calls, evidence);
                    calls.pop();
                }
                Step::Read(loc, value) => {
                    // Expand before grouping: macro invocation IDs depend on traversal order.
                    let mut chain = Vec::new();
                    for &site in calls.iter().rev() {
                        let mut next = Some(site);
                        while let Some(mut loc) = next {
                            next = loc.link_idx.and_then(|i| MACRO_MAP.get_loc(i));
                            loc.link_idx = None;
                            if !chain.contains(&loc) {
                                chain.push(loc);
                            }
                        }
                    }
                    let mut findings = self.0.lock().unwrap();
                    let finding = findings.entry(*loc).or_insert_with(|| Finding {
                        value,
                        scopes: Scopes::empty(),
                        certain: false,
                        chains: BTreeSet::new(),
                        evidence: BTreeSet::new(),
                    });
                    finding.scopes |= evidence.scopes;
                    finding.certain |= evidence.certain;
                    finding.chains.insert(chain);
                    let mut site = evidence.site;
                    site.link_idx = None;
                    finding.evidence.insert(site);
                }
            }
        }
    }

    pub(crate) fn report(&self) {
        for (loc, finding) in self.0.lock().unwrap().iter() {
            let severity = if finding.certain { Severity::Error } else { Severity::Warning };
            let msg = format!(
                "`modifier_value` requires character scope, but `{}` is evaluated in {} scope",
                finding.value, finding.scopes
            );
            let mut builder = report(ErrorKey::Scopes, severity).msg(msg).loc(*loc);
            // File table indices may differ between baseline and candidate loads.
            let source_order = |loc: &Loc| (loc.pathname(), loc.kind, loc.line, loc.column);
            let mut chains: Vec<_> = finding.chains.iter().collect();
            chains.sort_unstable_by(|a, b| {
                a.iter().map(source_order).cmp(b.iter().map(source_order))
            });
            for (index, chain) in chains.into_iter().enumerate() {
                for (depth, site) in chain.iter().enumerate() {
                    let tag = if depth == 0 { "value used here" } else { "called from here" };
                    builder = builder.loc_msg(*site, format!("call path {}: {tag}", index + 1));
                }
            }
            let mut evidence: Vec<_> = finding.evidence.iter().copied().collect();
            evidence.sort_unstable_by_key(source_order);
            for site in evidence {
                builder = builder.loc_msg(site, "evaluation scope established here");
            }
            builder.push();
        }
    }
}
