use sweep::rules::{Tier, registry};

fn parse_markdown_table(
    doc: &str,
    min_cols: usize,
    id_col: usize,
    tier_col: usize,
) -> Vec<(String, Tier)> {
    doc.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if !trimmed.starts_with('|') {
                return None;
            }
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if cells.len() < min_cols {
                return None;
            }
            let id_raw = cells[id_col];
            if !(id_raw.starts_with('`') && id_raw.ends_with('`')) {
                return None;
            }
            let id = id_raw.trim_matches('`').to_string();
            let tier_cell = cells[tier_col].trim_matches('`');
            let tier = match tier_cell {
                "+" | "~" => Tier::Safe,
                "!" => Tier::Caution,
                "#" => Tier::Destructive,
                _ => return None,
            };
            Some((id, tier))
        })
        .collect()
}

fn is_emoji(c: char) -> bool {
    matches!(
        c as u32,
        0x1F300..=0x1FAFF | 0x2600..=0x27BF
    )
}

#[test]
fn readme_and_catalog_rule_tables_match_registry() {
    let registry_rules: Vec<(String, Tier)> = registry()
        .into_iter()
        .map(|rule| (rule.id().to_string(), rule.tier()))
        .collect();

    let catalog = include_str!("../docs/RULES-CATALOG.md");
    let catalog_rules = parse_markdown_table(catalog, 5, 1, 2);
    assert_eq!(
        catalog_rules, registry_rules,
        "docs/RULES-CATALOG.md summary table must match rules::registry()"
    );

    let readme = include_str!("../README.md");
    let readme_rules = parse_markdown_table(readme, 4, 0, 1);
    assert_eq!(
        readme_rules, registry_rules,
        "README.md rule table must match rules::registry()"
    );
}

#[test]
fn readme_links_safety_and_contains_no_emoji() {
    let readme = include_str!("../README.md");
    assert!(
        readme.contains("docs/SAFETY.md"),
        "README must link docs/SAFETY.md"
    );
    assert!(
        !readme.chars().any(is_emoji),
        "README must contain no emoji (D13)"
    );
}
