use scc::HashMap as SccHashMap;

use crate::context::ScopeContext;
use crate::everything::Everything;
use crate::report::{ErrorKey, warn};
use crate::scopes::Scopes;
use crate::token::Token;

/// A registry of what is known about the scope types of variables.
/// There will be one registry per namespace (globals, global lists, variables, variable lists).
#[derive(Debug)]
pub struct VariableScopes {
    /// The string to be used when reporting scope conflicts to the user.
    namespace: &'static str,
    /// The registry. It is a hashmap that allows concurrent access and has internal mutability.
    /// The values are the scope types, and a bool that is true if the scope was overridden in
    /// configuration or false if the scope was deduced.
    scopes: SccHashMap<&'static str, (Scopes, bool)>,
}

impl VariableScopes {
    pub fn new(namespace: &'static str) -> Self {
        Self { namespace, scopes: SccHashMap::default() }
    }

    #[allow(dead_code)]
    pub fn config_override(&self, name: &'static str, scopes: Scopes) {
        self.scopes.upsert_sync(name, (scopes, true));
    }

    pub fn scopes(&self, name: &str) -> Scopes {
        self.known_scopes(name).unwrap_or(Scopes::all())
    }

    pub(crate) fn known_scopes(&self, name: &str) -> Option<Scopes> {
        self.scopes.read_sync(name, |_, (s, _)| *s)
    }

    /// During CK3 validation only configured types are safe to expose to callers.
    /// Check inferred types after all scripted effects and macro expansions have run.
    pub fn write(&self, name: &Token, scopes: Scopes, sc: &ScopeContext, data: &Everything) {
        #[cfg(feature = "ck3")]
        if crate::game::Game::is_ck3() {
            if !sc.unreachable_effect {
                data.variables.types.write(self.namespace, name, scopes);
            }
            return;
        }
        self.expect(name.as_str(), name, scopes);
    }

    pub fn write_target(
        &self,
        name: &Token,
        target: crate::trigger::TargetBinding,
        sc: &ScopeContext,
        data: &Everything,
    ) {
        #[cfg(feature = "ck3")]
        if crate::game::Game::is_ck3()
            && !sc.unreachable_effect
            && let Some(source) = target.variable
        {
            data.variables.types.copy(self.namespace, name, source);
            return;
        }
        self.write(name, target.scopes, sc, data);
    }

    pub fn read(&self, name: &'static str, token: &Token, scopes: Scopes, data: &Everything) {
        #[cfg(feature = "ck3")]
        if crate::game::Game::is_ck3() && !self.scopes.contains_sync(name) {
            data.variables.types.read((self.namespace, name), token, scopes);
            return;
        }
        self.expect(name, token, scopes);
    }

    pub fn expect(&self, name: &'static str, token: &Token, scopes: Scopes) {
        self.scopes
            .entry_sync(name)
            .and_modify(|(s, overridden)| {
                if s.intersects(scopes) {
                    if !*overridden {
                        *s &= scopes;
                    }
                } else {
                    let verb = if *overridden { "configured" } else { "deduced" };
                    let msg = format!(
                        "{}{name} was {verb} to be {s} but scope seems to be {scopes}",
                        self.namespace
                    );
                    warn(ErrorKey::Scopes).weak().msg(msg).loc(token).push();
                }
            })
            .or_insert((scopes, false));
    }
}
