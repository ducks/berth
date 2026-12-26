use freenet_stdlib::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const LIMIT: usize = 64;
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord, Clone)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    name: String,
    message: String,
}

fn encode(entries: &[Entry]) -> Result<Vec<u8>, ContractError> {
    serde_json::to_vec(entries).map_err(|_| ContractError::InvalidState)
}
fn decode(bytes: &[u8]) -> Result<Vec<Entry>, ContractError> {
    if bytes.len() > 65536 {
        return Err(ContractError::InvalidState);
    }
    let entries: Vec<Entry> =
        serde_json::from_slice(bytes).map_err(|_| ContractError::InvalidState)?;
    let valid =
        |s: &str, n| !s.trim().is_empty() && s.len() <= n && !s.chars().any(char::is_control);
    if entries.len() > LIMIT
        || entries.iter().any(|e| {
            e.id.len() != 32
                || !e
                    .id
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                || !valid(&e.name, 48)
                || !valid(&e.message, 280)
        })
        || entries.windows(2).any(|p| p[0].id >= p[1].id)
        || encode(&entries)? != bytes
    {
        return Err(ContractError::InvalidState);
    }
    Ok(entries)
}
fn merge(a: Vec<Entry>, b: Vec<Entry>) -> Vec<Entry> {
    let mut entries = BTreeMap::new();
    for e in a.into_iter().chain(b) {
        let old = entries.entry(e.id.clone()).or_insert_with(|| e.clone());
        *old = std::cmp::max(old.clone(), e);
        if entries.len() > LIMIT {
            entries.pop_first();
        }
    }
    entries.into_values().collect()
}
struct Guestbook;
#[contract]
impl ContractInterface for Guestbook {
    fn validate_state(
        _: Parameters<'static>,
        state: State<'static>,
        _: RelatedContracts<'static>,
    ) -> Result<ValidateResult, ContractError> {
        Ok(if decode(state.as_ref()).is_ok() {
            ValidateResult::Valid
        } else {
            ValidateResult::Invalid
        })
    }
    fn update_state(
        _: Parameters<'static>,
        state: State<'static>,
        changes: Vec<UpdateData<'static>>,
    ) -> Result<UpdateModification<'static>, ContractError> {
        let mut entries = decode(state.as_ref())?;
        for change in changes {
            let bytes: &[u8] = match &change {
                UpdateData::State(s) => s.as_ref(),
                UpdateData::Delta(d) => d.as_ref(),
                _ => return Err(ContractError::InvalidUpdate),
            };
            entries = merge(
                entries,
                decode(bytes).map_err(|_| ContractError::InvalidUpdate)?,
            );
        }
        Ok(UpdateModification::valid(State::from(encode(&entries)?)))
    }
    fn summarize_state(
        _: Parameters<'static>,
        state: State<'static>,
    ) -> Result<StateSummary<'static>, ContractError> {
        Ok(StateSummary::from(state.as_ref().to_vec()))
    }
    fn get_state_delta(
        _: Parameters<'static>,
        state: State<'static>,
        _: StateSummary<'static>,
    ) -> Result<StateDelta<'static>, ContractError> {
        Ok(StateDelta::from(state.as_ref().to_vec()))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn entry(i: usize) -> Entry {
        Entry {
            id: format!("{i:032x}"),
            name: "Alex".into(),
            message: "You are here.".into(),
        }
    }
    #[test]
    fn canonical_input() {
        let e = entry(1);
        assert!(decode(&encode(std::slice::from_ref(&e)).unwrap()).is_ok());
        for bad in [
            vec![e.clone(), e.clone()],
            vec![entry(2), entry(1)],
            vec![Entry {
                message: "é".repeat(141),
                ..e.clone()
            }],
            vec![Entry {
                name: "  ".into(),
                ..e.clone()
            }],
            vec![Entry {
                id: "--".into(),
                ..e.clone()
            }],
            (0..65).map(entry).collect(),
        ] {
            assert!(decode(&encode(&bad).unwrap()).is_err());
        }
        for bad in ["null", "[ ]", "[{}]", "[{", "[1]"] {
            assert!(decode(bad.as_bytes()).is_err())
        }
    }
    #[test]
    fn convergence() {
        let a: Vec<_> = (0..50).map(entry).collect();
        let b: Vec<_> = (35..85).map(entry).collect();
        let c = vec![
            Entry {
                message: "Z".into(),
                ..entry(50)
            },
            entry(100),
        ];
        let ab = merge(a.clone(), b.clone());
        assert_eq!(ab, merge(b.clone(), a.clone()));
        assert_eq!(merge(ab.clone(), ab.clone()), ab);
        assert_eq!(ab.len(), 64);
        assert_eq!(ab[0], entry(21));
        let abc = merge(ab, c.clone());
        assert_eq!(abc, merge(a, merge(c.clone(), b)));
        assert!(abc.contains(&c[0]));
        assert_eq!(abc, merge(c, abc.clone()));
        assert_eq!(
            merge(vec![entry(1)], vec![entry(2)]),
            vec![entry(1), entry(2)]
        );
    }
}
