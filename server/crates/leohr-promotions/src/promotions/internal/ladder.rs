//! C# `TechnologyParser`, `SeniorityParser`, `SeniorityLadder` and `PromotionLevel`: reading levels out of the
//! free-text roles and profiles the Employee API gives, and ordering them.

use leohr_core::entities::{Seniority, SubLevel, Technology};

/// A level that has active criteria on a technology (C# `PromotionLevel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromotionLevel {
    pub technology: Technology,
    pub seniority: Seniority,
    pub sub_level: SubLevel,
}

const TECHNOLOGY_KEYWORDS: &[(&str, Technology)] = &[
    ("flutter", Technology::Flutter),
    (".net", Technology::Dotnet),
    ("dotnet", Technology::Dotnet),
    ("c#", Technology::Dotnet),
    ("ruby", Technology::Ruby),
    ("php", Technology::Php),
    ("android", Technology::Android),
    ("ios", Technology::Ios),
    ("web ui", Technology::WebUi),
    ("webui", Technology::WebUi),
    ("front", Technology::WebUi),
];

/// C# `TechnologyParser.TryParse`: the first keyword (by priority) the profile contains, case-insensitively.
pub fn technology_from_profile(profile: Option<&str>) -> Option<Technology> {
    let profile = profile.filter(|p| !p.trim().is_empty())?.to_lowercase();
    TECHNOLOGY_KEYWORDS
        .iter()
        .find(|(keyword, _)| profile.contains(keyword))
        .map(|(_, technology)| *technology)
}

/// C# `SeniorityParser.TryParse`: the first word naming a seniority, and the last naming a sub-level other than
/// `None` ("Strong Junior" → `(Junior, Strong)`).
pub fn parse_role(role: &str) -> (Option<Seniority>, SubLevel) {
    let mut seniority = None;
    let mut sub_level = SubLevel::None;
    for part in role.split(' ').filter(|p| !p.is_empty()) {
        if seniority.is_none()
            && let Ok(s) = part.parse::<Seniority>()
        {
            seniority = Some(s);
        } else if let Ok(sl) = part.parse::<SubLevel>()
            && sl != SubLevel::None
        {
            sub_level = sl;
        }
    }
    (seniority, sub_level)
}

/// C# `SeniorityLadder.Rank(Seniority, SubLevel)`.
pub fn rank_of(seniority: Seniority, sub_level: SubLevel) -> i32 {
    let sub_levels = SubLevel::ALL.len();
    i32::try_from(seniority.ordinal() * sub_levels + sub_level.ordinal()).unwrap_or(i32::MAX)
}

/// C# `SeniorityLadder.Rank(string?)`: -1 when the role names no seniority.
pub fn rank(role: Option<&str>) -> i32 {
    match parse_role(role.unwrap_or_default()) {
        (Some(seniority), sub_level) => rank_of(seniority, sub_level),
        (None, _) => -1,
    }
}

/// The display name of a level: "Junior", "Strong Junior".
pub fn level_name(seniority: Seniority, sub_level: SubLevel) -> String {
    if sub_level == SubLevel::None {
        seniority.as_str().to_owned()
    } else {
        format!("{} {}", sub_level.as_str(), seniority.as_str())
    }
}

/// C# `SeniorityLadder.LevelsAbove`: the levels ranked above `role`, lowest first.
pub fn levels_above(levels: &[PromotionLevel], role: &str) -> Vec<String> {
    let current = rank(Some(role));
    if current < 0 {
        return Vec::new();
    }
    let mut above: Vec<(i32, &PromotionLevel)> = levels
        .iter()
        .map(|l| (rank_of(l.seniority, l.sub_level), l))
        .filter(|(r, _)| *r > current)
        .collect();
    above.sort_by_key(|(r, _)| *r);
    above
        .into_iter()
        .map(|(_, l)| level_name(l.seniority, l.sub_level))
        .collect()
}

/// C# `SeniorityLadder.FindNextLevel`.
pub fn find_next_level(levels: &[PromotionLevel], role: &str) -> Option<String> {
    levels_above(levels, role).into_iter().next()
}

/// C# `SeniorityLadder.Higher`: the higher of two roles as a level name (the first wins a tie).
pub fn higher(first: Option<&str>, second: Option<&str>) -> Option<String> {
    let higher_role = if rank(first) >= rank(second) { first } else { second };
    match parse_role(higher_role.unwrap_or_default()) {
        (Some(seniority), sub_level) => Some(level_name(seniority, sub_level)),
        (None, _) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_parse_like_the_csharp_parser() {
        assert_eq!(parse_role("Strong Junior"), (Some(Seniority::Junior), SubLevel::Strong));
        assert_eq!(
            parse_role(" junior  associate "),
            (Some(Seniority::Junior), SubLevel::Associate)
        );
        assert_eq!(parse_role("None Senior"), (Some(Seniority::Senior), SubLevel::None));
        assert_eq!(parse_role("Developer"), (None, SubLevel::None));
        assert_eq!(
            higher(Some(" Junior"), Some("Strong Junior")).as_deref(),
            Some("Strong Junior")
        );
        assert_eq!(higher(Some("x"), None), None);
        assert_eq!(rank(Some("Associate Intermediate")), 6);
    }

    #[test]
    fn profiles_map_to_technologies_by_priority() {
        assert_eq!(
            technology_from_profile(Some(".NET Developer")),
            Some(Technology::Dotnet)
        );
        assert_eq!(
            technology_from_profile(Some("Flutter / .NET")),
            Some(Technology::Flutter)
        );
        assert_eq!(technology_from_profile(Some("Frontend")), Some(Technology::WebUi));
        assert_eq!(technology_from_profile(Some("  ")), None);
        assert_eq!(technology_from_profile(Some("QA")), None);
    }
}
