//! Pure logic behind the file list: which rows are shown and how row numbers move.
use crate::assessment::VerdictLevel;
use std::collections::BTreeSet;

/// New position of row `index` once the rows in `removed` are gone; `None` if it was removed.
pub fn remap_index(index: usize, removed: &BTreeSet<usize>) -> Option<usize> {
    (!removed.contains(&index)).then(|| index - removed.range(..index).count())
}

/// Row to select after removing `removed`, with `remaining` rows left: the selected file if it
/// survived, otherwise the one that moved into its place (or the new last row).
pub fn selection_after_removal(
    selected: usize,
    removed: &BTreeSet<usize>,
    remaining: usize,
) -> usize {
    (selected - removed.range(..selected).count()).min(remaining.saturating_sub(1))
}

/// The row `delta` steps away from `current` among the `visible` rows (ascending row numbers),
/// stopping at the ends. From a hidden row, starts at the first (down) or last (up).
pub fn step_selection(visible: &[usize], current: usize, delta: isize) -> Option<usize> {
    let last = visible.len().checked_sub(1)?;
    let position = match visible.iter().position(|&row| row == current) {
        Some(position) => position.saturating_add_signed(delta).min(last),
        None if delta < 0 => last,
        None => 0,
    };
    Some(visible[position])
}

/// Which files the list shows, on top of the name search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListFilter {
    #[default]
    All,
    /// Files with findings or an error.
    Warnings,
    /// Files whose source verdict is exactly this one.
    Verdict(VerdictLevel),
}

pub fn matches(
    filter: ListFilter,
    query: &str,
    name: &str,
    warnings: bool,
    verdict: Option<VerdictLevel>,
) -> bool {
    let category = match filter {
        ListFilter::All => true,
        ListFilter::Warnings => warnings,
        ListFilter::Verdict(wanted) => verdict == Some(wanted),
    };
    category && name.to_lowercase().contains(&query.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_keys_walk_only_visible_rows_and_stop_at_ends() {
        let v = [2, 5, 9];
        assert_eq!(step_selection(&v, 5, 1), Some(9));
        assert_eq!(step_selection(&v, 9, 1), Some(9));
        assert_eq!(step_selection(&v, 2, -1), Some(2));
        assert_eq!(step_selection(&v, 4, 1), Some(2));
        assert_eq!(step_selection(&[], 0, 1), None);
    }

    #[test]
    fn indices_shift_past_removed_entries() {
        let removed = std::collections::BTreeSet::from([1, 3]);
        assert_eq!(remap_index(0, &removed), Some(0));
        assert_eq!(remap_index(1, &removed), None);
        assert_eq!(remap_index(2, &removed), Some(1));
        assert_eq!(remap_index(4, &removed), Some(2));
    }

    #[test]
    fn selection_moves_to_the_next_survivor_or_the_last_one() {
        use std::collections::BTreeSet;
        // Selected file survives: it keeps being selected at its new position.
        assert_eq!(selection_after_removal(3, &BTreeSet::from([0]), 4), 2);
        // Selected file removed: the file that followed it takes over.
        assert_eq!(selection_after_removal(1, &BTreeSet::from([1, 2]), 3), 1);
        // The last one removed: step back.
        assert_eq!(selection_after_removal(4, &BTreeSet::from([4]), 4), 3);
        // Nothing left.
        assert_eq!(selection_after_removal(0, &BTreeSet::from([0]), 0), 0);
    }

    #[test]
    fn filter_combines_name_query_and_category() {
        use VerdictLevel::*;
        let f = ListFilter::Verdict(LikelyFake);
        assert!(matches(f, "", "a.flac", false, Some(LikelyFake)));
        assert!(!matches(f, "", "a.flac", true, Some(LikelyGenuine)));
        assert!(!matches(f, "", "a.flac", false, None));
        assert!(matches(ListFilter::All, "BÀI", "bài hát.flac", false, None));
        assert!(!matches(ListFilter::Warnings, "", "a.flac", false, None));
    }
}
