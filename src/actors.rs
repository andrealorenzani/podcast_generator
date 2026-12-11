// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The actors of the podcast: at most five, each with a voice model or a description.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{Error, Result, invalid, refused};

pub const MAX_ACTORS: usize = 5;
const MAX_NAME_CHARS: usize = 40;
const MAX_DESCRIPTION_CHARS: usize = 500;
/// Number of editor colours; each actor keeps one.
const COLOURS: u8 = MAX_ACTORS as u8;

/// How an actor sounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Voice {
    /// A saved voice model (trained or imported).
    Model { voice_id: Uuid },
    /// A voice described in words. `reference` is the SHA-256 of the sample designed once.
    Description {
        description: String,
        #[serde(default)]
        reference: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Actor {
    pub id: Uuid,
    pub name: String,
    pub colour: u8,
    pub voice: Voice,
}

/// What the page sends to create or change an actor: exactly one of the two voices.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ActorInput {
    pub name: String,
    #[serde(default)]
    pub voice_id: Option<Uuid>,
    #[serde(default)]
    pub description: Option<String>,
}

impl ActorInput {
    fn voice(&self) -> Result<Voice> {
        let description = self
            .description
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty());
        match (self.voice_id, description) {
            (Some(voice_id), None) => Ok(Voice::Model { voice_id }),
            (None, Some(text)) => {
                if text.chars().count() > MAX_DESCRIPTION_CHARS {
                    return Err(invalid(format!(
                        "the voice description is longer than {MAX_DESCRIPTION_CHARS} characters"
                    )));
                }
                Ok(Voice::Description {
                    description: text.to_string(),
                    reference: None,
                })
            }
            (Some(_), Some(_)) => Err(invalid(
                "choose either a voice model or a description, not both",
            )),
            (None, None) => Err(invalid("choose a voice model or write a voice description")),
        }
    }
}

/// Checks the rules that make a name work in all three text formats.
pub fn validate_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let starts_with_letter = chars.next().is_some_and(char::is_alphabetic);
    if !starts_with_letter || !chars.all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        return Err(invalid(
            "a name starts with a letter and contains only letters, digits, '-' and '_'",
        ));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(invalid(format!(
            "a name has at most {MAX_NAME_CHARS} characters"
        )));
    }
    let lower = name.to_lowercase();
    if lower == "discussion" || lower.starts_with("xml") {
        return Err(invalid(format!("'{name}' is a reserved name")));
    }
    Ok(())
}

/// Whether two names are the same ignoring case.
pub fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The configured actors; the first one is the default.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Actors(pub Vec<Actor>);

impl Actors {
    pub fn names(&self) -> Vec<String> {
        self.0.iter().map(|a| a.name.clone()).collect()
    }

    pub fn by_name(&self, name: &str) -> Option<&Actor> {
        self.0.iter().find(|a| same_name(&a.name, name))
    }

    pub fn get(&self, id: Uuid) -> Result<&Actor> {
        self.0
            .iter()
            .find(|a| a.id == id)
            .ok_or_else(|| Error::NotFound("no such actor".into()))
    }

    pub fn get_mut(&mut self, id: Uuid) -> Result<&mut Actor> {
        self.0
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or_else(|| Error::NotFound("no such actor".into()))
    }

    fn check_name_free(&self, name: &str, except: Option<Uuid>) -> Result<()> {
        validate_name(name)?;
        if self
            .0
            .iter()
            .any(|a| Some(a.id) != except && same_name(&a.name, name))
        {
            return Err(invalid(format!(
                "there is already an actor called '{name}'"
            )));
        }
        Ok(())
    }

    pub fn add(&mut self, input: &ActorInput) -> Result<Actor> {
        if self.0.len() >= MAX_ACTORS {
            return Err(refused(format!(
                "there can be at most {MAX_ACTORS} actors; remove one first"
            )));
        }
        let name = input.name.trim();
        self.check_name_free(name, None)?;
        let colour = (0..COLOURS)
            .find(|c| self.0.iter().all(|a| a.colour != *c))
            .unwrap_or(0);
        let actor = Actor {
            id: Uuid::new_v4(),
            name: name.to_string(),
            colour,
            voice: input.voice()?,
        };
        self.0.push(actor.clone());
        Ok(actor)
    }

    /// Changes an actor. Returns the old name when it was renamed, so that the page
    /// can offer to update the episode text.
    pub fn update(&mut self, id: Uuid, input: &ActorInput) -> Result<Option<String>> {
        let name = input.name.trim().to_string();
        self.check_name_free(&name, Some(id))?;
        let mut voice = input.voice()?;
        let actor = self.get_mut(id)?;
        // The designed sample stays as long as the description does not change.
        if let (
            Voice::Description {
                description: new,
                reference,
            },
            Voice::Description {
                description: old,
                reference: kept,
            },
        ) = (&mut voice, &actor.voice)
            && new == old
        {
            *reference = kept.clone();
        }
        actor.voice = voice;
        let old = std::mem::replace(&mut actor.name, name);
        Ok((old != actor.name).then_some(old))
    }

    pub fn remove(&mut self, id: Uuid) -> Result<()> {
        self.get(id)?;
        self.0.retain(|a| a.id != id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn described(name: &str) -> ActorInput {
        ActorInput {
            name: name.into(),
            description: Some("a calm adult voice".into()),
            ..Default::default()
        }
    }

    // covers: REQ-060
    #[test]
    fn a_sixth_actor_is_refused() {
        let mut actors = Actors::default();
        for name in ["Andrea", "Beatrice", "Carlo", "Dora", "Elio"] {
            actors.add(&described(name)).unwrap();
        }
        assert!(matches!(
            actors.add(&described("Fabio")),
            Err(Error::Refused(_))
        ));
        let mut colours: Vec<u8> = actors.0.iter().map(|a| a.colour).collect();
        colours.sort();
        assert_eq!(colours, vec![0, 1, 2, 3, 4]);
    }

    // covers: REQ-061, REQ-064
    #[test]
    fn exactly_one_kind_of_voice() {
        let mut actors = Actors::default();
        let neither = ActorInput {
            name: "Andrea".into(),
            ..Default::default()
        };
        assert!(actors.add(&neither).is_err());
        let both = ActorInput {
            voice_id: Some(Uuid::new_v4()),
            ..described("Andrea")
        };
        assert!(actors.add(&both).is_err());
        let model = ActorInput {
            name: "Andrea".into(),
            voice_id: Some(Uuid::new_v4()),
            description: Some("  ".into()),
        };
        assert!(matches!(
            actors.add(&model).unwrap().voice,
            Voice::Model { .. }
        ));
        let long = ActorInput {
            description: Some("x".repeat(501)),
            ..described("Bea")
        };
        assert!(actors.add(&long).is_err());
    }

    // covers: REQ-051
    #[test]
    fn name_rules() {
        for good in ["Andrea", "Nicolò", "a1", "Anna-Maria", "dr_who"] {
            validate_name(good).unwrap();
        }
        for bad in [
            "",
            "1abc",
            "-a",
            "two words",
            "a:b",
            "<x>",
            "discussion",
            "Discussion",
            "xmlFoo",
            "XML",
            &"a".repeat(41),
        ] {
            assert!(validate_name(bad).is_err(), "{bad}");
        }
        let mut actors = Actors::default();
        actors.add(&described("Andrea")).unwrap();
        assert!(actors.add(&described("ANDREA")).is_err());
        assert!(actors.by_name("andrea").is_some());
    }

    // covers: REQ-062, REQ-063
    #[test]
    fn rename_reports_the_old_name_and_remove_works() {
        let mut actors = Actors::default();
        let id = actors.add(&described("Andrea")).unwrap().id;
        if let Voice::Description { reference, .. } = &mut actors.get_mut(id).unwrap().voice {
            *reference = Some("hash".into());
        }
        assert_eq!(
            actors.update(id, &described("Marco")).unwrap(),
            Some("Andrea".into())
        );
        assert_eq!(actors.update(id, &described("Marco")).unwrap(), None);
        // Same description: the fixed sample is kept.
        assert!(matches!(
            &actors.get(id).unwrap().voice,
            Voice::Description {
                reference: Some(_),
                ..
            }
        ));
        let changed = ActorInput {
            description: Some("a deep voice".into()),
            ..described("Marco")
        };
        actors.update(id, &changed).unwrap();
        assert!(matches!(
            &actors.get(id).unwrap().voice,
            Voice::Description {
                reference: None,
                ..
            }
        ));
        actors.remove(id).unwrap();
        assert!(actors.remove(id).is_err());
        assert!(actors.names().is_empty());
    }
}
