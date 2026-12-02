//! The Event Schedule: an Event's Event Times with its repeat rule.

use super::{EventTimes, RepeatRule};
use crate::Result;

/// An Event Schedule: an Event's Event Times and, for a Recurring Event, its
/// repeat rule built at them. The fields are private and nothing here takes a
/// built [`RepeatRule`], so no Event has a rule built at other times than its
/// own.
#[derive(Debug, Clone)]
pub(crate) struct EventSchedule {
    times: EventTimes,
    rule: Option<RepeatRule>,
}

impl EventSchedule {
    /// The Event Schedule at `times` of an Event that doesn't repeat.
    pub(crate) fn once(times: EventTimes) -> Self {
        Self { times, rule: None }
    }

    /// The Event Schedule at `times` of a Recurring Event with the rule `text`:
    /// [`CoreError::InvalidRepeat`] when it doesn't build there
    /// ([`RepeatRule::build`]).
    ///
    /// [`CoreError::InvalidRepeat`]: crate::CoreError::InvalidRepeat
    pub(crate) fn repeating(times: EventTimes, text: String) -> Result<Self> {
        let rule = Some(RepeatRule::build(text, &times)?);
        Ok(Self { times, rule })
    }

    pub(crate) fn times(&self) -> &EventTimes {
        &self.times
    }

    pub(crate) fn rule(&self) -> Option<&RepeatRule> {
        self.rule.as_ref()
    }

    /// This Event Schedule at `times`, its rule built again at them:
    /// [`CoreError::InvalidRepeat`] when it doesn't build there.
    ///
    /// [`CoreError::InvalidRepeat`]: crate::CoreError::InvalidRepeat
    pub(crate) fn at(&self, times: EventTimes) -> Result<Self> {
        match &self.rule {
            Some(rule) => Self::repeating(times, rule.text().to_owned()),
            None => Ok(Self::once(times)),
        }
    }
}
