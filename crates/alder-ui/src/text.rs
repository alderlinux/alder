//! The words the kit writes itself. A label names the job, never the product (owner, 12 December
//! 2026): "Open in Terminal", not the name of the terminal that happens to be installed.

use alder_view::{Job, Readiness};

/// The words of a handoff row.
pub fn job(job: Job) -> &'static str {
    match job {
        Job::Terminal => "Open in Terminal",
        Job::Editor => "Open in Editor",
        Job::VsCode => "Open in VS Code",
        Job::ShowInFiles => "Show in Files",
        Job::Monitor => "Open in Monitor",
        Job::Groves => "Open in Groves",
    }
}

/// The small note after a row that cannot simply run, if it needs one.
pub fn readiness(r: Readiness) -> Option<&'static str> {
    match r {
        Readiness::Ready => None,
        Readiness::StartsGroveFirst => Some("stopped, starts it first"),
        Readiness::Unavailable => Some("nothing opens this"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_job_has_its_words_and_none_names_a_product_of_the_mockups() {
        let words: Vec<&str> = Job::ALL.iter().map(|j| job(*j)).collect();
        assert_eq!(
            words,
            [
                "Open in Terminal",
                "Open in Editor",
                "Open in VS Code",
                "Show in Files",
                "Open in Monitor",
                "Open in Groves"
            ]
        );
        for w in &words {
            for banned in [
                "Ghostty",
                "Text",
                "Terminal here",
                "Open terminal",
                "Open VS Code",
            ] {
                assert_ne!(*w, banned);
            }
            assert!(!w.contains("Ghostty"));
        }
    }

    #[test]
    fn a_stopped_grove_says_it_starts_first() {
        assert_eq!(
            readiness(Readiness::StartsGroveFirst),
            Some("stopped, starts it first")
        );
        assert_eq!(readiness(Readiness::Ready), None);
    }
}
