use super::{Dispatch, Modifiers, PresentedFrame, ViewInteraction};

/// Physical keyboard facts for [`crate::session::host::ViewHost::held_key`].
#[derive(Clone, Copy, Debug)]
pub enum HeldKey {
    SpaceDown { repeat: bool, modifiers: Modifiers },
    SpaceUp,
    End,
}

#[derive(Default)]
pub(super) enum Space {
    #[default]
    Free,
    Held {
        identity: String,
        token: u64,
        handle: u64,
    },
    Spent,
}

impl Space {
    fn end(&mut self, dispatches: &mut Vec<Dispatch>) -> bool {
        let Self::Held {
            ref identity,
            handle,
            ..
        } = *self
        else {
            return false;
        };
        dispatches.push(Dispatch::HeldSpace {
            identity: identity.clone(),
            handle,
            held: false,
        });
        *self = Self::Spent;
        true
    }

    pub(super) fn reconcile(
        &mut self,
        next: &PresentedFrame,
        dispatches: &mut Vec<Dispatch>,
    ) -> bool {
        let Self::Held {
            identity,
            token,
            handle,
        } = self
        else {
            return false;
        };
        if let Some(index) = next.index_of(identity) {
            let node = &next.nodes[index];
            if let Some(current) = node.on_held_space {
                *handle = current;
                if !node.inert
                    && node.input.as_ref().and_then(|input| input.edit_token) == Some(*token)
                {
                    return false;
                }
            }
        }
        self.end(dispatches)
    }
}

impl ViewInteraction {
    /// The focused editor whose `heldKeys` lists Space: its identity, edit token and handle.
    fn space_editor(&self) -> Option<(String, u64, u64)> {
        self.frame.as_ref()?.nodes.iter().find_map(|node| {
            let handle = node.on_held_space?;
            let token = node.input.as_ref()?.edit_token?;
            (!node.inert).then(|| (node.identity.to_string(), token, handle))
        })
    }

    pub(crate) fn lists_space(&self) -> bool {
        !self.inert && self.space_editor().is_some()
    }

    /// Whether to consume the press and whether a report waits.
    pub(crate) fn held_key(&mut self, event: HeldKey) -> (bool, bool) {
        match event {
            HeldKey::SpaceDown { repeat, modifiers } => {
                // A fresh press of a spent key: it was let go where nobody here heard it.
                if matches!(self.space, Space::Spent) && !repeat {
                    self.space = Space::Free;
                }
                if !matches!(self.space, Space::Free) {
                    return (true, false);
                }
                if self.inert || repeat || modifiers.ctrl || modifiers.meta || modifiers.alt {
                    return (false, false);
                }
                let Some((identity, token, handle)) = self.space_editor() else {
                    return (false, false);
                };
                self.space = Space::Held {
                    identity: identity.clone(),
                    token,
                    handle,
                };
                self.dispatches.push(Dispatch::HeldSpace {
                    identity,
                    handle,
                    held: true,
                });
                (true, true)
            }
            HeldKey::SpaceUp | HeldKey::End => {
                let reported = self.space.end(&mut self.dispatches);
                if matches!(event, HeldKey::SpaceUp) {
                    self.space = Space::Free;
                }
                (false, reported)
            }
        }
    }
}
