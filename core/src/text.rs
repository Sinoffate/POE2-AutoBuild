//! How things are written in a sentence.

/// `a, b and c`
pub(crate) fn listed(all: &[String]) -> String {
    match all {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => all.concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::listed;

    #[test]
    fn a_list_reads_like_a_sentence() {
        let all = ["fire", "cold", "lightning"].map(String::from);
        assert_eq!([0, 1, 2, 3].map(|n| listed(&all[..n])), ["", "fire", "fire and cold", "fire, cold and lightning"]);
    }
}
