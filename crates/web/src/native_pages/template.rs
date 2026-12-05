//! Parse a trusted build artifact once so substituted values are not rescanned.

pub(super) struct Template(Vec<Part>);

enum Part {
    Literal(String),
    Slot(usize),
}

impl Template {
    pub(super) fn parse(mut source: &str, slots: &[(&str, usize)]) -> anyhow::Result<Self> {
        let mut output = Vec::new();
        let mut counts = vec![0; slots.len()];
        while let Some((offset, index, marker)) = slots
            .iter()
            .enumerate()
            .filter_map(|(index, (marker, _))| {
                source.find(marker).map(|offset| (offset, index, *marker))
            })
            .min_by_key(|(offset, _, _)| *offset)
        {
            output.push(Part::Literal(Self::literal(&source[..offset])?));
            counts[index] += 1;
            output.push(Part::Slot(index));
            source = &source[offset + marker.len()..];
        }
        output.push(Part::Literal(Self::literal(source)?));
        for ((marker, expected), actual) in slots.iter().zip(counts) {
            anyhow::ensure!(
                actual == *expected,
                "native shell slot {marker}: expected {expected}, found {actual}"
            );
        }
        Ok(Self(output))
    }

    fn literal(source: &str) -> anyhow::Result<String> {
        anyhow::ensure!(
            !source.contains("__SLORAY_") && !source.contains("<!--sl:slot:"),
            "unknown native shell slot"
        );
        Ok(source.into())
    }

    pub(super) fn render(&self, values: &[&str]) -> String {
        let mut result = String::new();
        for part in &self.0 {
            result.push_str(match part {
                Part::Literal(text) => text,
                Part::Slot(index) => values[*index],
            });
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_expected_slots_and_counts_are_accepted() {
        let slot = "__SLORAY_TITLE__";
        assert!(Template::parse(slot, &[(slot, 2)]).is_err());
        assert!(Template::parse("__SLORAY_UNKNOWN__", &[]).is_err());
        assert!(Template::parse("<!--sl:slot:unknown-->", &[]).is_err());
        let repeated = format!("{slot} before {slot}");
        let template = Template::parse(&repeated, &[(slot, 2)]).unwrap();
        assert_eq!(template.render(&[slot]), repeated);
    }
}
