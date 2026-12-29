use crate::protocol::field;
use crate::{
    DisplayList,
    animation::{Prepared, Timeline, records::Inventory},
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
    time::Duration,
};

pub(super) enum FrameAnimations<'a> {
    Disabled,
    /// Nobody presents this layout. A focus check ends before layout if the editor stays.
    Trial(Option<&'a str>),
    Explicit(&'a Prepared),
    Collected {
        inventory: Inventory,
        timeline: Box<Timeline>,
        now: Duration,
        /// When the frame is expected on screen.
        sample: Duration,
        /// The unpresented frame this one is prepared ahead of.
        base: Option<Box<Prepared>>,
        frame: Option<Box<Prepared>>,
        visible: BTreeSet<crate::scene::node::Identity>,
    },
}

impl FrameAnimations<'_> {
    pub(super) fn validate(&self, records: &[crate::protocol::Record]) -> Result<(), String> {
        match self {
            Self::Disabled => validate_record_animations(records, None),
            Self::Trial(_) => records
                .iter()
                .filter_map(|record| record.get(field::ANIMATION))
                .try_for_each(|source| crate::animation::decode_definition(source).map(|_| ())),
            Self::Explicit(frame) => validate_record_animations(records, Some(frame)),
            Self::Collected { .. } => Ok(()),
        }
    }

    /// The frame composed at `offsets` with this frame's animation, once. Composed from
    /// `base`'s layout; a composed `base` comes back when nothing moves.
    pub(super) fn compose<'d>(
        &mut self,
        records: &[crate::protocol::Record],
        base: Base<'d>,
        offsets: &HashMap<String, f32>,
        palette: &crate::theme::Palette,
    ) -> Result<(Cow<'d, DisplayList>, bool), String> {
        match self {
            Self::Disabled => Ok((base.at_rest(offsets)?, false)),
            Self::Trial(_) => Ok((base.at_rest(offsets)?, false)),
            Self::Explicit(frame) => compose(base, offsets, frame, &BTreeMap::new())
                .map(|display| (display, !frame.visuals().is_empty())),
            Self::Collected {
                inventory,
                timeline,
                now,
                sample,
                base: ahead,
                frame,
                visible,
            } => {
                // A pass that composed and then fell back to the full path composes again.
                if let Some(earlier) = frame.take() {
                    timeline.discard(&earlier);
                }
                let retained = Arc::clone(base.retained());
                let candidate = inventory.reconcile(records)?;
                let transitions = transition_inputs(records, &retained, palette)?;
                let realized: BTreeSet<_> = records
                    .iter()
                    .zip(retained.nodes.iter())
                    .filter(|(record, _)| record.has(field::ANIMATION))
                    .map(|(_, node)| node.identity.clone())
                    .chain(transitions.iter().map(|input| input.identity.clone()))
                    .collect();
                let mut prepared = timeline.prepare_frame(
                    *now,
                    *sample,
                    candidate.definitions(),
                    transitions,
                    realized.iter().map(|id| &**id),
                    ahead.as_deref(),
                )?;
                let recomposed = !prepared.visuals().is_empty();
                let keyframed: BTreeMap<_, _> = candidate
                    .effects()
                    .filter_map(|(identity, effect)| {
                        Some((realized.get(identity)?.clone(), effect.reach()))
                    })
                    .collect();
                // Keyframes that cannot reach the screen from the rest box are left out of the
                // composition; the frame follows.
                let rendered = compose(base, offsets, &prepared, &keyframed)?;
                *visible = visible_at_rest(&rendered, &realized);
                prepared.hide(
                    keyframed
                        .keys()
                        .filter(|identity| !visible.contains(*identity)),
                );
                visible.extend(moving(&prepared));
                *inventory = candidate;
                *frame = Some(Box::new(prepared));
                Ok((rendered, recomposed))
            }
        }
    }
}

/// What a frame's animation composes from: the layout at rest already composed at the
/// frame's offsets, or only its retained layout.
// Built once per animated frame and moved into `compose`; boxing would only add an allocation.
#[allow(clippy::large_enum_variant)]
pub(super) enum Base<'d> {
    Composed(Cow<'d, DisplayList>),
    Retained(&'d Arc<crate::scene::retained::RetainedLayout>),
}

impl<'d> Base<'d> {
    fn retained(&self) -> &Arc<crate::scene::retained::RetainedLayout> {
        match self {
            Self::Composed(display) => &display.retained,
            Self::Retained(retained) => retained,
        }
    }

    fn at_rest(self, offsets: &HashMap<String, f32>) -> Result<Cow<'d, DisplayList>, String> {
        match self {
            Self::Composed(display) => Ok(display),
            Self::Retained(retained) => retained.compose(offsets).map(Cow::Owned),
        }
    }
}

/// Each realized node with a transition: its natively resolved paint, the presence values it
/// enters from and leaves toward, and where it was laid out (for an exit ghost).
fn transition_inputs(
    records: &[crate::protocol::Record],
    retained: &Arc<crate::scene::retained::RetainedLayout>,
    palette: &crate::theme::Palette,
) -> Result<Vec<crate::animation::transition::Input>, String> {
    use crate::animation::{presence, transition};
    let mut blocked = None;
    let mut inputs = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let parts = eases_parts(record);
        let link = record
            .string(field::GLASS_ID)
            .filter(|_| retained.glasses[index].is_some());
        let definition = match record.fields.transition()? {
            authored if link.is_some() => transition::TransitionDef::glass(authored),
            Some(definition) if parts => definition.with_parts(),
            Some(definition) => definition,
            None if parts => transition::TransitionDef::parts(),
            None => continue,
        };
        let blocked = blocked.get_or_insert_with(|| retained.transform_blocked());
        let mut target = retained.resolved(index, blocked[index]);
        let node = &retained.nodes[index];
        let [_, _, w, h] = node.bounds;
        // A pressed button may have a transient scale. Its resting
        // geometry still belongs to the link when the press releases.
        if let Some(id) = link
            && let Some(parent) = retained.parents[index]
            && !retained.top_layer[index]
        {
            target.glass = Some(Arc::new(transition::GlassLink {
                id: id.to_owned(),
                parent: retained.nodes[parent].identity.clone(),
                radii: node
                    .radii
                    .unwrap_or([[node.radius; 2]; 4])
                    .map(|[x, y]| x.min(y).min(w.min(h) * 0.5)),
            }));
        }
        // Presence values resolve as the build did: lines inside a lifted surface take its pair.
        let palette = palette.under(retained.grounds[index]);
        let presence = |id| {
            record
                .state_style(id)
                .map(|delta| presence::apply(record, &target, delta, &palette, [w, h]))
                .transpose()
        };
        let (starting, exit) = (
            presence(crate::protocol::state::STARTING)?,
            presence(crate::protocol::state::EXIT)?,
        );
        inputs.push(transition::Input {
            identity: retained.nodes[index].identity.clone(),
            definition,
            origin: exit
                .is_some()
                .then(|| transition::Origin(Arc::clone(retained), index)),
            target,
            starting,
            exit,
        });
    }
    Ok(inputs)
}

/// A slider or switch eases its parts between states even without a transition of its own.
fn eases_parts(record: &crate::protocol::Record) -> bool {
    matches!(
        record.tag,
        crate::protocol::tag::SLIDER | crate::protocol::tag::SWITCH
    )
}

/// The realized nodes on screen from their rest box, widened by where their keyframes reach.
fn visible_at_rest(
    display: &DisplayList,
    realized: &BTreeSet<crate::scene::node::Identity>,
) -> BTreeSet<crate::scene::node::Identity> {
    display
        .nodes
        .iter()
        .enumerate()
        .filter(|(index, node)| {
            let [_, _, w, h] = display.reachable(*index);
            realized.contains(&*node.identity) && w > 0.0 && h > 0.0
        })
        .map(|(_, node)| node.identity.clone())
        .collect()
}

/// The nodes a transition moves or resizes. They run to their end wherever they rest: one that
/// leaves the screen, or closes to nothing, shows there until then.
fn moving(frame: &Prepared) -> impl Iterator<Item = crate::scene::node::Identity> + '_ {
    frame
        .visuals()
        .iter()
        .filter(|(_, visual)| {
            visual.transition.transform.is_some() || visual.transition.size.is_some()
        })
        .map(|(identity, _)| identity.clone())
}

/// `base` composed with `frame`'s overrides, `keyframed` nodes' keyframes only while they can
/// reach the screen.
fn compose<'d>(
    base: Base<'d>,
    offsets: &HashMap<String, f32>,
    frame: &Prepared,
    keyframed: &BTreeMap<crate::scene::node::Identity, crate::animation::Reach>,
) -> Result<Cow<'d, DisplayList>, String> {
    let ghosts = frame.ghosts();
    if frame.visuals().is_empty() && ghosts.is_empty() {
        base.at_rest(offsets)
    } else if ghosts.is_empty() {
        base.retained()
            .compose_keyframed(offsets, frame.visuals(), keyframed)
            .map(Cow::Owned)
    } else {
        base.retained()
            .with_ghosts(&ghosts)
            .compose_keyframed(offsets, frame.visuals(), keyframed)
            .map(Cow::Owned)
    }
}

fn validate_record_animations(
    records: &[crate::protocol::Record],
    frame: Option<&crate::animation::Prepared>,
) -> Result<(), String> {
    if !records.iter().any(|record| record.has(field::ANIMATION)) {
        return Ok(());
    }
    let frame = frame.ok_or("VIEW_ANIMATION: page requires animation presentation scheduling")?;
    for (record, identity) in records.iter().zip(crate::protocol::identities(records)) {
        if let Some(source) = record.get(field::ANIMATION) {
            let definition = crate::animation::decode_definition(source)?;
            if !frame.contains_definition(&identity, &definition) {
                return Err("VIEW_ANIMATION: frame definition does not match View record".into());
            }
        }
    }
    Ok(())
}
