//! A Recurring Event's excluded dates (ticket 219): the recurrence IDs of
//! its cancelled Occurrences, in the Normal Form until ticket 257 (ADR
//! 0022), as a set. The
//! Local Store keeps them as one text, sorted and each once; this module
//! alone splits and joins that text.

use std::collections::BTreeSet;

use super::recurrence_id::NormalForm;

/// A Recurring Event's excluded dates: the recurrence IDs of its cancelled
/// Occurrences in the Normal Form, each once. A stored text with one that
/// doesn't read fails the read ([`Self::read`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExcludedDates(BTreeSet<NormalForm>);

impl ExcludedDates {
    /// The excluded dates in `text`, as the Local Store keeps them,
    /// untrusted: recurrence IDs separated by commas, in any order, with
    /// repeats, spaces and empty entries ignored. None when one doesn't read.
    pub fn read(text: &str) -> Option<Self> {
        text.split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(NormalForm::read)
            .collect()
    }

    /// The text the Local Store writes: sorted, each once, separated by
    /// commas.
    pub fn to_text(&self) -> String {
        let ids: Vec<String> = self.iter().map(NormalForm::to_text).collect();
        ids.join(",")
    }

    /// The recurrence IDs, sorted.
    pub fn iter(&self) -> impl Iterator<Item = NormalForm> + '_ {
        self.0.iter().copied()
    }

    /// These with the Occurrence `id` added.
    pub fn with(&self, id: NormalForm) -> Self {
        self.iter().chain([id]).collect()
    }

    /// Those `keep` keeps.
    pub fn filter(&self, keep: impl Fn(NormalForm) -> bool) -> Self {
        self.iter().filter(|id| keep(*id)).collect()
    }
}

impl FromIterator<NormalForm> for ExcludedDates {
    fn from_iter<T: IntoIterator<Item = NormalForm>>(ids: T) -> Self {
        Self(ids.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_as_written_sorted_and_each_once() {
        let dates = ExcludedDates::read(
            " 2026-10-19T09:00:00,2026-10-12T9:0:0,,2026-10-12T09:00:00,2026-10-12",
        )
        .unwrap();

        let text = dates.to_text();
        assert_eq!(text, "2026-10-12,2026-10-12T09:00:00,2026-10-19T09:00:00");
        assert_eq!(ExcludedDates::read(&text), Some(dates));
    }

    /// One that doesn't read fails them all, so that none is left out: an
    /// Occurrence the user cancelled would come back.
    #[test]
    fn one_that_doesnt_read_fails_the_read() {
        for id in ["yesterday", "2026-10-19T09:00:00[Europe/Berlin]"] {
            let text = format!("2026-10-12T09:00:00,{id}");
            assert_eq!(ExcludedDates::read(&text), None, "{id}");
        }
    }
}
