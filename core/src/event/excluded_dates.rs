//! A Recurring Event's excluded dates (ticket 219): the recurrence IDs of
//! its cancelled Occurrences, in the Normal Form (ADR 0012), as a set. The
//! Local Store keeps them as one text, sorted and each once; this module
//! alone splits and joins that text.

use std::collections::BTreeSet;

use chrono::NaiveDateTime;

use super::recurrence_id::NormalForm;
use super::rule::start_of_id;

/// A Recurring Event's excluded dates: the recurrence IDs of its cancelled
/// Occurrences in the Normal Form, each once. Every one names an original
/// start ([`start_of_id`]): a stored text with one that doesn't fails the
/// read ([`Self::read`]), and one that doesn't is never added, but written
/// to the Log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExcludedDates(BTreeSet<String>);

impl ExcludedDates {
    /// The excluded dates in `text`, as the Local Store keeps them,
    /// untrusted: recurrence IDs separated by commas, in any order, with
    /// repeats, spaces and empty entries ignored. None when one doesn't read.
    pub fn read(text: &str) -> Option<Self> {
        text.split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(|id| start_of_id(id).map(|_| id.to_owned()))
            .collect::<Option<_>>()
            .map(Self)
    }

    /// The text the Local Store writes: sorted, each once, separated by
    /// commas.
    pub fn to_text(&self) -> String {
        self.ids().collect::<Vec<_>>().join(",")
    }

    /// The recurrence IDs, sorted.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    /// The original starts they name, midnight for a date.
    pub fn starts(&self) -> impl Iterator<Item = NaiveDateTime> {
        self.ids().filter_map(start_of_id)
    }

    /// These with the Occurrence `id` added.
    pub fn with(&self, id: &NormalForm) -> Self {
        Self(self.0.iter().cloned().chain(readable(id)).collect())
    }

    /// Those `keep` keeps.
    pub fn filter(&self, keep: impl Fn(&str) -> bool) -> Self {
        Self(self.0.iter().filter(|id| keep(id)).cloned().collect())
    }

    /// Those `map` keeps, each as it gives it.
    pub fn filter_map(&self, map: impl Fn(&str) -> Option<NormalForm>) -> Self {
        self.ids().filter_map(map).collect()
    }
}

/// The text of `id` when it names an original start, as every excluded
/// date does; otherwise none, and the Log says it was left out.
fn readable(id: &NormalForm) -> Option<String> {
    if start_of_id(id.as_str()).is_none() {
        log::warn!("{}", left_out_line(id));
        return None;
    }
    Some(id.as_str().to_owned())
}

/// The Log line for a recurrence ID left out of a Recurring Event's
/// excluded dates.
fn left_out_line(id: &NormalForm) -> String {
    format!(
        "Left the recurrence ID {:?} out of the excluded dates: it names no start",
        id.as_str()
    )
}

impl FromIterator<NormalForm> for ExcludedDates {
    fn from_iter<T: IntoIterator<Item = NormalForm>>(ids: T) -> Self {
        Self(ids.into_iter().flat_map(|id| readable(&id)).collect())
    }
}

#[cfg(test)]
mod tests {
    use chrono_tz::Tz;

    use super::*;
    use crate::ical::read::Time;

    #[test]
    fn a_recurrence_id_that_names_no_start_is_left_out_and_logged() {
        let dates = ExcludedDates::read("2026-10-12T09:00:00").unwrap();
        let wall = "2026-10-19T09:00:00".parse().unwrap();
        let zoned = NormalForm::of(Time::Wall(wall, Some(Tz::Europe__Berlin)));

        assert_eq!(dates.with(&zoned), dates);
        assert_eq!(
            left_out_line(&zoned),
            "Left the recurrence ID \"2026-10-19T09:00:00[Europe/Berlin]\" out of the \
             excluded dates: it names no start"
        );
    }
}
