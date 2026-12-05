use super::Definition;
use crate::protocol::{Record, identities};
use crate::protocol::{field, tag};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone)]
struct Owner {
    list: String,
    key: String,
}

#[derive(Clone)]
struct Entry {
    definition: Definition,
    owners: Vec<Owner>,
}

#[derive(Clone, Default)]
pub(crate) struct Inventory(BTreeMap<String, Entry>);

struct List {
    keys: Option<HashSet<String>>,
    realized: HashSet<String>,
}

impl Inventory {
    pub(crate) fn effects(&self) -> impl Iterator<Item = (&str, &super::Effect)> + '_ {
        self.0
            .iter()
            .map(|(id, entry)| (id.as_str(), &entry.definition.effect))
    }

    pub(crate) fn definitions(&self) -> impl Iterator<Item = (String, Definition)> + '_ {
        self.0
            .iter()
            .map(|(id, entry)| (id.clone(), entry.definition.clone()))
    }

    /// Reconcile a fully measured View candidate, never an intermediate list window.
    pub(crate) fn reconcile(&self, records: &[Record]) -> Result<Self, String> {
        if self.0.is_empty() && !records.iter().any(|record| record.has(field::ANIMATION)) {
            return Ok(Self::default());
        }
        let ids = identities(records);
        let mut lists: HashMap<String, List> = HashMap::new();
        let mut owners: Vec<Vec<Owner>> = Vec::with_capacity(records.len());
        for (index, record) in records.iter().enumerate() {
            let mut path = record.parent.map(|p| owners[p].clone()).unwrap_or_default();
            if let Some(parent) = record.parent.filter(|p| records[*p].tag == tag::LIST) {
                lists
                    .get_mut(&*ids[parent])
                    .unwrap()
                    .realized
                    .insert(record.key.clone());
                path.push(Owner {
                    list: ids[parent].to_string(),
                    key: record.key.clone(),
                });
            }
            owners.push(path);
            if record.tag == tag::LIST {
                let keys = record
                    .get(field::LIST_ITEM_KEYS)
                    .map(crate::layout::list::decode_item_keys)
                    .transpose()?
                    .map(|keys| {
                        keys.iter()
                            .map(|key| crate::layout::list::item_key(key))
                            .collect()
                    });
                lists.insert(
                    ids[index].to_string(),
                    List {
                        keys,
                        realized: HashSet::new(),
                    },
                );
            }
        }
        let mut next = BTreeMap::new();
        for (id, entry) in &self.0 {
            for owner in &entry.owners {
                let Some(list) = lists.get(&owner.list) else {
                    break;
                };
                let keys = list
                    .keys
                    .as_ref()
                    .ok_or("VIEW_ANIMATION: virtual rows require itemKeys")?;
                if !keys.contains(&owner.key) {
                    break;
                }
                if !list.realized.contains(&owner.key) {
                    // An evicted outer row hides its nested lists as well.
                    next.insert(id.clone(), entry.clone());
                    break;
                }
            }
        }
        for (index, record) in records.iter().enumerate() {
            let Some(source) = record.get(field::ANIMATION) else {
                continue;
            };
            for owner in &owners[index] {
                if lists[&owner.list].keys.is_none() {
                    return Err("VIEW_ANIMATION: virtual rows require itemKeys".into());
                }
            }
            next.insert(
                ids[index].to_string(),
                Entry {
                    definition: super::decode_definition(source)?,
                    owners: owners[index].clone(),
                },
            );
        }
        Ok(Self(next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(
        tag: usize,
        parent: Option<usize>,
        key: &str,
        fields: Vec<(usize, serde_json::Value)>,
    ) -> Record {
        Record {
            tag,
            parent,
            key: key.into(),
            test_id: String::new(),
            text: String::new(),
            fields: fields.into(),
            refused: Vec::new(),
            identity: Default::default(),
        }
    }
    #[test]
    fn nested_inventories_preserve_evicted_descendants_and_prune_visible_removals() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../packages/lingxia-view/tests/fixtures/animations.json"
        ))
        .unwrap();
        let mut records = vec![
            record(
                6,
                None,
                "",
                vec![(
                    crate::protocol::field::LIST_ITEM_KEYS,
                    serde_json::json!(["outer"]),
                )],
            ),
            record(0, Some(0), "key:\"outer\"", vec![]),
            record(
                6,
                Some(1),
                "",
                vec![(
                    crate::protocol::field::LIST_ITEM_KEYS,
                    serde_json::json!(["inner"]),
                )],
            ),
            record(0, Some(2), "key:\"inner\"", vec![]),
            record(
                0,
                Some(3),
                "chart",
                vec![(
                    crate::protocol::field::ANIMATION,
                    fixture["chart-in"].clone(),
                )],
            ),
        ];
        let original = Inventory::default().reconcile(&records).unwrap();
        assert_eq!(original.definitions().count(), 1);
        assert_eq!(
            original
                .reconcile(&records[..1])
                .unwrap()
                .definitions()
                .count(),
            1
        );
        assert_eq!(
            original
                .reconcile(&records[..3])
                .unwrap()
                .definitions()
                .count(),
            1
        );
        assert_eq!(
            original
                .reconcile(&records[..2])
                .unwrap()
                .definitions()
                .count(),
            0
        );
        let id = records[2].fields[0].0;
        records[2].fields.set(id, serde_json::json!([]));
        assert_eq!(
            original
                .reconcile(&records[..3])
                .unwrap()
                .definitions()
                .count(),
            0
        );
        let id = records[0].fields[0].0;
        records[0].fields.set(id, serde_json::json!([]));
        assert_eq!(
            original
                .reconcile(&records[..1])
                .unwrap()
                .definitions()
                .count(),
            0
        );
        records[0].fields = Default::default();
        assert!(original.reconcile(&records[..1]).is_err());
        assert_eq!(
            original.definitions().count(),
            1,
            "failed collection leaves prior inventory intact"
        );
    }
}
