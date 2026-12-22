use regex::Regex;
use std::sync::LazyLock;

#[derive(serde::Serialize, Debug, Clone, PartialEq, Eq)]
pub struct EffectDefinition {
    pub kind: &'static str,
    pub amount: i64,
    pub secondary_amount: i64,
}

pub fn clean_printed_text(value: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
    let value = value
        .replace("<hr>", "\n")
        .replace("<ev>", "")
        .replace("</ev>", "");
    html_escape::decode_html_entities(&TAG.replace_all(&value, ""))
        .trim()
        .to_owned()
}

fn effect(clause: &str) -> Option<EffectDefinition> {
    static PATTERNS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        [
            ("draw", r"抽取(\d+)张卡牌"),
            ("heal_leader", r"回复自己的主战者(\d+)点生命值"),
            ("damage_enemy_leader", r"对对手的主战者造成(\d+)点伤害"),
            ("damage_own_leader", r"对自己的主战者造成(\d+)点伤害"),
            ("restore_mana", r"回复自己(\d+)点能量点"),
            ("buff_self", r"本随从\+(\d+)/\+(\d+)"),
        ]
        .into_iter()
        .map(|(kind, pattern)| (kind, Regex::new(&format!("^{pattern}$")).unwrap()))
        .collect()
    });
    PATTERNS.iter().find_map(|&(kind, ref pattern)| {
        let captures = pattern.captures(clause)?;
        Some(EffectDefinition {
            kind,
            amount: captures[1].parse().ok()?,
            secondary_amount: match captures.get(2) {
                Some(value) => value.as_str().parse().ok()?,
                None => 0,
            },
        })
    })
}

/// Reject the entire fanfare if any clause requires unsupported behavior.
pub fn parse_fanfare(texts: &[String]) -> (Vec<EffectDefinition>, bool) {
    let joined = texts.join("\n");
    let base = joined.split("<hr>").next().unwrap_or_default();
    if !base.contains("入场曲") {
        return (vec![], false);
    }
    let clean = clean_printed_text(base);
    let Some((_, body)) = clean.split_once("【入场曲】") else {
        return (vec![], false);
    };
    let mut effects = vec![];
    for clause in body.split(['。', '\n']).map(str::trim) {
        if matches!(clause, "" | "【守护】" | "【疾驰】" | "【突进】") {
            continue;
        }
        let Some(parsed) = effect(clause) else {
            return (vec![], false);
        };
        effects.push(parsed);
    }
    (effects, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_effects_before_evolution() {
        let (effects, supported) = parse_fanfare(&[
            "<color=Keyword>【入场曲】</color>抽取&#49;张卡牌。".into(),
            "【守护】。本随从+2/+3。<hr>抽取4张卡牌".into(),
        ]);
        assert!(supported);
        assert_eq!(
            effects,
            [
                EffectDefinition {
                    kind: "draw",
                    amount: 1,
                    secondary_amount: 0
                },
                EffectDefinition {
                    kind: "buff_self",
                    amount: 2,
                    secondary_amount: 3
                },
            ]
        );
    }

    #[test]
    fn reject_partial_or_evolved_only() {
        for text in ["【入场曲】抽取1张卡牌。未知", "<hr>【入场曲】抽取1张卡牌"]
        {
            assert_eq!(parse_fanfare(&[text.into()]), (vec![], false));
        }
    }
}
