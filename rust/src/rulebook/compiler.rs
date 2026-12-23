//! Fail closed on unsupported grammar and on unresolved token dependencies.
use super::*;
use crate::Card;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactFilter {
    #[serde(rename = "card_type")]
    pub _kind: Follower,
    #[serde(rename = "tribe_name")]
    pub _tribe: ArtifactTribe,
}
#[derive(Debug, Clone, Deserialize)]
pub enum ArtifactTribe {
    #[serde(rename = "创造物")]
    Artifact,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryFilter {
    pub card_id: i64,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Op {
    #[serde(skip)]
    pub use_event_source: bool,
    #[serde(skip)]
    pub fusion_names: bool,
    #[serde(skip)]
    pub use_source_cost: bool,
    #[serde(skip)]
    pub source_attack: bool,
    #[serde(skip)]
    pub boost_amount: Option<i64>,
    pub faith_id: Option<String>,
    pub emblem_id: Option<String>,
    #[serde(skip)]
    pub emblem_source: i64,
    #[serde(skip)]
    pub banish_costs: Option<Vec<i64>>,
    #[serde(skip)]
    pub modes: Vec<(String, Vec<Op>)>,
    #[cfg(feature = "four-l")]
    #[serde(skip)]
    pub mode_labels: Vec<String>,
    pub kind: String,
    pub target_tribe_id_filter: Option<i64>,
    pub target_tribe_name_filter: Option<String>,
    pub target_evolved_filter: Option<bool>,
    pub target_cost_min: Option<i64>,
    pub target_cost_max: Option<i64>,
    pub target_card_type_filter: Option<String>,
    pub mode: Option<String>,
    pub hand_filter: Option<HandFilter>,
    pub history_filter: Option<HandFilter>,
    #[serde(default)]
    pub highest_base_cost_only: bool,
    #[serde(skip)]
    pub spell_key: Option<String>,
    #[serde(skip)]
    pub own_amulet_key: Option<String>,
    #[serde(default)]
    pub distinct_card_names: bool,
    #[serde(skip)]
    pub wheel: bool,
    #[serde(skip)]
    pub replacement: Vec<i64>,
    #[serde(skip)]
    pub halve_health: bool,
    #[serde(skip)]
    pub negative_source_attack: bool,
    #[serde(skip)]
    pub last_words_only: bool,
    #[serde(skip)]
    pub count_key: Option<String>,
    #[serde(skip)]
    pub health_key: Option<String>,
    #[serde(skip)]
    pub crest_target_count: bool,
    #[serde(skip)]
    pub other_board_count: bool,
    #[serde(skip)]
    pub combo_cost: bool,
    #[serde(skip)]
    pub draw_all_named: Option<i64>,
    pub life_min_filter: Option<i64>,
    pub life_max_filter: Option<i64>,
    pub deck_card_id_filter: Option<i64>,
    pub deck_ability_filter: Option<String>,
    pub card_type_filter: Option<String>,
    pub class_id_filter: Option<i64>,
    pub cost_min_filter: Option<i64>,
    pub cost_max_filter: Option<i64>,
    #[serde(skip)]
    pub branches: Option<[Vec<Op>; 2]>,
    pub target_key: Option<String>,
    pub keyword: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    pub target: String,
    #[serde(default)]
    pub amount: i64,
    #[serde(default)]
    pub include_leader: bool,
    pub duration: Option<String>,
    pub attack: Option<i64>,
    pub health: Option<i64>,
    #[serde(skip)]
    pub copy_source_stats: bool,
    pub restriction: Option<String>,
    pub turn_end_banish_timing: Option<String>,
    pub turn_end_destroy_timing: Option<String>,
    pub target_class_id_filter: Option<i64>,
    pub target_damaged_filter: Option<bool>,
    pub target_keyword_filter: Option<WardFilter>,
    pub target_super_evolved_filter: Option<bool>,
    pub target_attacked_this_turn_filter: Option<bool>,
    pub target_exclude_tribe_name_filter: Option<String>,
    #[serde(skip)]
    pub expression: Option<Amount>,
    #[serde(default)]
    pub secondary_amount: i64,
    #[serde(skip)]
    pub mirror_amount: bool,
    #[serde(default)]
    pub exclude_attack_target: bool,
    #[serde(default)]
    pub exclude_source: bool,
    pub exclude_bound_key: Option<String>,
    #[serde(default)]
    pub requires_target: bool,
    pub target_count: Option<usize>,
    #[serde(default)]
    pub requires_full_target_count: bool,
    #[serde(skip)]
    pub leftmost_one: bool,
    #[serde(skip)]
    pub leftmost_two: bool,
    pub candidate_extreme: Option<Extreme>,
    pub target_card_id_filter: Option<i64>,
    pub card_id_filter: Option<i64>,
    pub card_id: Option<i64>,
    #[serde(default)]
    pub conditions: Vec<Condition>,
    #[serde(skip)]
    pub filters: Vec<UnitFilter>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    EvidenceActedThisTurn,
    AmuletActedThisTurn,
    ControllerHandSameCurrentCostCountAtLeast {
        value: usize,
    },

    PlayedCostRange {
        value: u8,
    },
    ListenerActivationCountEquals {
        value: u8,
    },
    EmblemActivationOdd,
    ControllerHandTopBaseCostSumGreaterThanOpponent {
        value: usize,
    },
    ControllerBoardHas {
        keyword_filter: Option<LastWordsFilter>,
        card_id_filter: Option<i64>,
        card_type_filter: Option<String>,
        cost_min: Option<i64>,
        cost_max: Option<i64>,
        value: Option<usize>,
        evolved_filter: Option<bool>,
        super_evolved_filter: Option<bool>,
    },
    ControllerEnteredFollowerDistinctCountAtLeast {
        value: usize,
        #[serde(rename = "filter")]
        _filter: ArtifactFilter,
    },
    ControllerEnteredFollowerCountAtLeast {
        value: usize,
        filter: EntryFilter,
    },
    ControllerHealthAtMost {
        value: i32,
    },
    ControllerHealthAtLeast {
        value: i32,
    },
    ControllerHealthGreaterThanOpponent,
    OpponentHealthAtMost {
        value: i32,
    },
    OpponentHealthAtLeast {
        value: i32,
    },
    ControllerBoardCountAtLeast {
        value: usize,
    },
    OpponentBoardCountAtLeast {
        value: usize,
    },
    ControllerHandCountAtLeast {
        value: usize,
        filter: Option<HandFilter>,
    },
    SourceHealthAtMost {
        value: i64,
    },
    ControllerEvolutionsThisMatchAtLeast {
        value: usize,
    },
    OpponentEvolutionsThisMatchAtLeast {
        value: usize,
    },
    SourceAttackBelowHealth,
    SourceAttackAboveHealth,
    ControllerEvidenceAtLeast {
        value: u32,
    },
    AvailableManaAtLeast {
        value: u8,
    },
    SourceFusionCountAtLeast {
        value: usize,
    },
    AttackTargetExists,
    SourceEvolved,
    SourceSpellboostCountAtLeast {
        value: i64,
    },
    AttackedLeaderLastTurn,
    ControllerSuperEvolutionUnlocked,
    ControllerMaxManaAtLeast {
        value: u8,
    },
    OpponentMaxManaAtLeast {
        value: u8,
    },
    ControllerDeckHasNoDuplicates,
    ControllerOverflow,
    OpponentOverflow,
    SourceCardTypeIs {
        card_type: String,
    },
    SourceCostEquals {
        value: i64,
    },
    SourceSuperEvolved,
    ControllerFollowerAttacksThisTurnAtMost {
        value: usize,
    },
    ControllerComboAtLeast {
        value: usize,
    },
    ControllerCooperationAtLeast {
        value: usize,
    },
    Not {
        conditions: Vec<Condition>,
    },
}
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum UnitFilter {
    TargetHealthAtLeast { value: i64 },
    TargetHealthAtMost { value: i64 },
    TargetAttackAtLeast { value: i64 },
    TargetAttackAtMost { value: i64 },
}
impl UnitFilter {
    pub fn matches(&self, attack: i64, health: i64) -> bool {
        match *self {
            Self::TargetHealthAtLeast { value } => health >= value,
            Self::TargetHealthAtMost { value } => health <= value,
            Self::TargetAttackAtLeast { value } => attack >= value,
            Self::TargetAttackAtMost { value } => attack <= value,
        }
    }
}
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Amount {
    ControllerEnteredFollowerDistinctCount {
        #[serde(rename = "filter")]
        _filter: ArtifactFilter,
    },
    ControllerEnteredFollowerCount {
        filter: EntryFilter,
    },
    OpponentMissingHealth {},
    ControllerEmblemCount {},
    ControllerEarthSigils {},
    ControllerEvidence {},
    EvidenceActed {},
    Multiply {
        values: Vec<Amount>,
    },
    ControllerHandCount {
        filter: Option<HandFilter>,
    },
    BoundCardAttack {
        binding_key: String,
    },
    BoundCardCost {
        binding_key: String,
    },
    Constant {
        value: i64,
    },
    ControllerCombo {},
    OpponentCombo {},
    ControllerBoardCount {
        filter: Option<FollowerFilter>,
    },
    OpponentBoardCount {
        filter: Option<FollowerFilter>,
    },
    Add {
        values: Vec<Amount>,
    },
    Subtract {
        values: Vec<Amount>,
    },
}
#[derive(Debug, Clone, Deserialize)]
pub enum LastWordsFilter {
    #[serde(rename = "谢幕曲")]
    LastWords,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowerFilter {
    pub tribe_name: Option<String>,
    pub cost_min: Option<i64>,
    pub card_type: Follower,
    pub keyword: Option<WardFilter>,
}
#[derive(Debug, Clone, Deserialize)]
pub enum WardFilter {
    #[serde(rename = "守护")]
    Ward,
}
#[derive(Debug, Clone, Deserialize)]
pub enum Follower {
    #[serde(rename = "随从")]
    Unit,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandFilter {
    pub exclude_card_ids: Option<Vec<i64>>,
    pub keyword: Option<String>,
    pub card_ids: Option<Vec<i64>>,
    pub card_name: Option<String>,
    pub tribe_id: Option<i64>,
    pub card_id: Option<i64>,
    pub tribe_name: Option<String>,
    pub card_type: Option<String>,
    pub cost_min: Option<i64>,
    pub cost_max: Option<i64>,
    pub class_id: Option<i64>,
}
impl HandFilter {
    pub fn matches(&self, c: &Card) -> bool {
        self.matches_as(c, &c.card_type)
    }
    pub fn matches_as(&self, c: &Card, kind: &str) -> bool {
        self.exclude_card_ids
            .as_ref()
            .is_none_or(|ids| !ids.contains(&c.card_id))
            && self
                .keyword
                .as_ref()
                .is_none_or(|kw| c.ability_keywords.contains(kw))
            && self
                .card_ids
                .as_ref()
                .is_none_or(|ids| ids.contains(&c.card_id))
            && self.card_name.as_ref().is_none_or(|name| name == &c.name)
            && self.tribe_id.is_none_or(|id| id == c.tribe_id)
            && self.card_id.is_none_or(|id| id == c.card_id)
            && self.tribe_name.as_ref().is_none_or(|t| t == &c.tribe_name)
            && self.card_type.as_ref().is_none_or(|t| t == kind)
            && self.cost_min.is_none_or(|n| c.cost >= n)
            && self.cost_max.is_none_or(|n| c.cost <= n)
            && self.class_id.is_none_or(|n| n == c.class_id)
    }
}
impl Amount {
    fn valid_cost_keys(&self, seen: &BTreeSet<String>) -> bool {
        match self {
            Self::BoundCardAttack { binding_key } | Self::BoundCardCost { binding_key } => {
                seen.contains(binding_key)
            }
            Self::Multiply { values } | Self::Add { values } | Self::Subtract { values } => {
                values.iter().all(|v| v.valid_cost_keys(seen))
            }
            _ => true,
        }
    }
    pub fn evaluate(
        &self,
        boards: &impl Fn(usize, Option<&FollowerFilter>) -> i64,
        plays: [usize; 2],
        resources: [i64; 6],
        entered: &BTreeMap<i64, usize>,
        cost: &impl Fn(&str, bool) -> i64,
        hand: &impl Fn(Option<&HandFilter>) -> i64,
    ) -> i64 {
        let eval = |x: &Amount| x.evaluate(boards, plays, resources, entered, cost, hand);
        match self {
            Self::ControllerHandCount { filter } => hand(filter.as_ref()),
            Self::BoundCardAttack { binding_key } => cost(binding_key, true),
            Self::BoundCardCost { binding_key } => cost(binding_key, false),
            Self::Constant { value } => *value,
            Self::ControllerCombo {} => plays[0] as i64,
            Self::OpponentCombo {} => plays[1] as i64,

            Self::ControllerEnteredFollowerCount { filter } => {
                entered.get(&filter.card_id).copied().unwrap_or_default() as i64
            }
            Self::ControllerEarthSigils {} => resources[0],
            Self::ControllerEvidence {} => resources[1],
            Self::ControllerEnteredFollowerDistinctCount { .. } => resources[3],
            Self::OpponentMissingHealth {} => resources[5],
            Self::ControllerEmblemCount {} => resources[4],
            Self::EvidenceActed {} => resources[2],
            Self::Multiply { values } => values.iter().map(eval).fold(1i64, i64::saturating_mul),
            Self::ControllerBoardCount { filter } => boards(0, filter.as_ref()),
            Self::OpponentBoardCount { filter } => boards(1, filter.as_ref()),
            Self::Add { values } => values.iter().map(eval).fold(0i64, i64::saturating_add),
            Self::Subtract { values } => values
                .iter()
                .map(eval)
                .reduce(i64::saturating_sub)
                .unwrap_or(0)
                .max(0),
        }
    }
}
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extreme {
    HighestHealth,
    LowestHealth,
    HighestAttack,
    LowestAttack,
}
impl Extreme {
    pub fn key(self, attack: i64, health: i64) -> i64 {
        match self {
            Self::HighestHealth => health,
            Self::LowestHealth => health.saturating_neg(),
            Self::HighestAttack => attack,
            Self::LowestAttack => attack.saturating_neg(),
        }
    }
}
impl Op {
    fn valid_bindings(ops: &[Op], seen: &mut BTreeSet<String>) -> bool {
        for op in ops {
            if op.count_key.as_ref().is_some_and(|key| !seen.contains(key)) {
                return false;
            }
            if op
                .health_key
                .as_ref()
                .is_some_and(|key| !seen.contains(key))
            {
                return false;
            }
            if op.spell_key.as_ref().is_some_and(|key| !seen.contains(key)) {
                return false;
            }
            if op
                .own_amulet_key
                .as_ref()
                .is_some_and(|key| !seen.contains(key))
            {
                return false;
            }
            if op
                .exclude_bound_key
                .as_ref()
                .is_some_and(|k| op.target != "random_enemy_unit" || !seen.contains(k))
            {
                return false;
            }
            if op
                .expression
                .as_ref()
                .is_some_and(|expr| !expr.valid_cost_keys(seen))
            {
                return false;
            }
            for (_, branch) in &op.modes {
                if !Self::valid_bindings(branch, &mut seen.clone()) {
                    return false;
                }
            }
            if let Some(branches) = &op.branches {
                for branch in branches {
                    if !Self::valid_bindings(branch, &mut seen.clone()) {
                        return false;
                    }
                }
            }
            if op.target == "previous_target" {
                if !op.target_key.as_ref().is_some_and(|k| seen.contains(k)) {
                    return false;
                }
            } else if let Some(key) = &op.target_key
                && !seen.insert(key.clone())
            {
                return false;
            }
        }
        true
    }
    fn missing_dependency(&self, repo: &Repository, programs: &BTreeMap<i64, Program>) -> bool {
        (self.kind == "add_earth_sigils" && !programs.contains_key(&90031210))
            || self
                .modes
                .iter()
                .any(|(_, ops)| ops.iter().any(|op| op.missing_dependency(repo, programs)))
            || self.replacement.iter().any(|id| !programs.contains_key(id))
            || self.card_id.is_some_and(|id| {
                !programs.contains_key(&id)
                    || ((self.kind == "summon"
                        || self.kind == "transform" && !self.target.ends_with("hand"))
                        && repo
                            .get(id)
                            .is_none_or(|c| !matches!(c.card_type.as_str(), "随从" | "护符")))
            })
            || self.branches.as_ref().is_some_and(|b| {
                b.iter()
                    .flatten()
                    .any(|op| op.missing_dependency(repo, programs))
            })
    }
    fn needs_choice(&self) -> bool {
        (self.kind != "random_choice" && !self.modes.is_empty())
            || self.is_selected()
            || self
                .branches
                .as_ref()
                .is_some_and(|b| b.iter().flatten().any(Self::needs_choice))
    }
    pub fn is_selected(&self) -> bool {
        matches!(
            self.target.as_str(),
            "enemy_unit_or_leader"
                | "own_board"
                | "enemy_board"
                | "any_board"
                | "own_hand" | "own_graveyard_card"
                | "own_unit"
                | "enemy_unit"
                | "any_unit"
        )
    }
    fn parse_granted_words(mut data: Value) -> Option<Self> {
        let steps = data.as_object_mut()?.remove("operations")?;
        let mut op: Self = serde_json::from_value(data).ok()?;
        if matches!(op.target.as_str(), "own_unit" | "self")
            && steps == json!([{"kind":"summon_copy","target":"self"}])
        {
            op.kind = "grant_resummon".into();
        } else if op.target == "all_own_units"
            && op.target_tribe_name_filter.as_deref() == Some("人偶")
            && steps == json!([{"kind":"damage_leader","target":"enemy_leader","amount":2}])
        {
            op.kind = "grant_puppet_damage".into();
        } else if op.target == "previous_target" && op.target_key.is_some() {
            if steps == json!([{"kind":"draw","target":"own_leader","amount":1}]) {
                op.kind = "grant_draw".into();
            } else if steps == json!([{"kind":"summon","target":"own_leader","card_id":10242210}]) {
                op.kind = "grant_summon".into();
                op.card_id = Some(10242210);
            } else {
                return None;
            }
        } else {
            return None;
        }
        Some(op)
    }
    pub(crate) fn parse(raw: &Value) -> Option<Self> {
        if !matches!(
            raw["kind"].as_str(),
            Some(
                "earth_rite"
                    | "necromancy"
                    | "repeat"
                    | "random_choice"
                    | "choose_one"
                    | "grant_last_words"
                    | "target_exists"
                    | "conditional"
            )
        ) {
            return Self::parse_leaf(raw);
        }
        let mut data = raw.clone();
        if raw["kind"] == "earth_rite" || raw["kind"] == "necromancy" || raw["kind"] == "repeat" {
            if raw
                .as_object()?
                .keys()
                .any(|k| !matches!(k.as_str(), "kind" | "operations" | "amount" | "target"))
                || raw.get("target").is_some_and(|t| t != "own_leader")
            {
                return None;
            }
            let amount = if raw["amount"].is_object() {
                1
            } else {
                raw["amount"].as_u64()?
            };
            if !(1..=100).contains(&amount) {
                return None;
            }
            let mut op: Self = serde_json::from_value(
                json!({"kind":raw["kind"],"target":"own_leader","amount":amount}),
            )
            .ok()?;
            if raw["amount"].is_object() {
                op.expression = Some(serde_json::from_value(raw["amount"].clone()).ok()?);
            }
            let ops = raw["operations"]
                .as_array()?
                .iter()
                .map(Self::parse)
                .collect::<Option<Vec<_>>>()?;
            op.branches = Some([ops, vec![]]);
            return Some(op);
        }
        if raw["kind"] == "random_choice" {
            let mut choice = raw.clone();
            choice["kind"] = json!("choose_one");
            choice["choose_count"] = choice.as_object_mut()?.remove("amount")?;
            let wheel = choice.as_object_mut()?.remove("history_key");
            let mut op = Self::parse(&choice)?;
            if let Some(key) = wheel {
                if !matches!(
                    key.as_str(),
                    Some("slaus_positive_wheel" | "slaus_negative_wheel")
                ) {
                    return None;
                }
                op.wheel = true;
            }
            if op.modes.len() < 2
                || op
                    .modes
                    .iter()
                    .any(|(_, ops)| ops.is_empty() || ops.iter().any(Self::needs_choice))
            {
                return None;
            }
            op.kind = "random_choice".into();
            return Some(op);
        }
        if raw["kind"] == "choose_one" {
            if raw
                .as_object()?
                .keys()
                .any(|k| !matches!(k.as_str(), "kind" | "options" | "choose_count" | "target"))
                || raw.get("target").is_some_and(|t| t != "own_leader")
            {
                return None;
            }
            let mut op: Self =
                serde_json::from_value(json!({"kind":"choose_one","target":"own_leader"})).ok()?;
            let options = raw["options"].as_array()?;
            let count = match raw.get("choose_count") {
                Some(n) => usize::try_from(n.as_u64()?).ok()?,
                None => 1,
            };
            if options.len() > 16 || !(1..=options.len()).contains(&count) {
                return None;
            }
            op.target_count = Some(count);
            for option in options {
                if option
                    .as_object()?
                    .keys()
                    .any(|k| !matches!(k.as_str(), "id" | "label" | "operations"))
                {
                    return None;
                }
                let id = option["id"].as_str()?;
                if id.is_empty() || op.modes.iter().any(|(k, _)| k == id) {
                    return None;
                }
                let ops = option["operations"]
                    .as_array()?
                    .iter()
                    .map(Self::parse)
                    .collect::<Option<Vec<_>>>()?;
                #[cfg(feature = "four-l")]
                op.mode_labels.push(option["label"].as_str().unwrap_or_default().to_owned());
                op.modes.push((id.into(), ops));
            }
            return Some(op);
        }
        if raw["kind"] == "grant_last_words" {
            return Self::parse_granted_words(data);
        }
        if raw["kind"] == "target_exists" {
            let yes = data
                .as_object_mut()?
                .remove("then")?
                .as_array()?
                .iter()
                .map(Self::parse)
                .collect::<Option<Vec<_>>>()?;
            let no = match data.as_object_mut()?.remove("else") {
                Some(v) => v
                    .as_array()?
                    .iter()
                    .map(Self::parse)
                    .collect::<Option<Vec<_>>>()?,
                None => vec![],
            };
            let mut op: Self = serde_json::from_value(data).ok()?;
            if !matches!(
                op.target.as_str(),
                "enemy_unit_or_leader"
                    | "own_unit"
                    | "all_board"
                    | "all_enemy_units"
                    | "all_own_units"
                    | "random_enemy_unit"
                    | "random_own_unit"
                    | "all_own_amulets"
            ) || op.target_key.is_some()
            {
                return None;
            }
            op.branches = Some([yes, no]);
            return Some(op);
        }
        if raw["kind"] == "conditional"
            && let Some(key) = raw["condition_target_key"].as_str()
        {
            if raw["conditions"] == json!([{"type":"target_card_type_is","card_type":"法术"}]) {
                data.as_object_mut()?.remove("condition_target_key");
                data["conditions"] = json!([]);
                let mut op = Self::parse(&data)?;
                op.spell_key = Some(key.to_string());
                return Some(op);
            }
            if raw["conditions"]
                != json!([{"type":"target_is_own"},{"type":"target_card_type_is","card_type":"护符"}])
            {
                return None;
            }
            data.as_object_mut()?.remove("condition_target_key");
            data["conditions"] = json!([]);
            let mut op = Self::parse(&data)?;
            op.own_amulet_key = Some(key.to_string());
            return Some(op);
        }
        if raw["kind"] == "conditional" {
            if raw.as_object()?.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "kind" | "conditions" | "target" | "then" | "else"
                )
            }) || raw.get("target").is_some_and(|t| t != "own_leader")
            {
                return None;
            }
            let parse_branch = |a: &Value| {
                a.as_array()?
                    .iter()
                    .map(Self::parse)
                    .collect::<Option<Vec<_>>>()
            };
            let yes = parse_branch(raw.get("then")?)?;
            let no = match raw.get("else") {
                Some(v) => parse_branch(v)?,
                None => vec![],
            };

            let mut op: Self = serde_json::from_value(
                json!({"kind":"conditional","target":"own_leader","conditions":raw["conditions"]}),
            )
            .ok()?;
            op.branches = Some([yes, no]);
            return Some(op);
        }

        None
    }
    fn parse_leaf(raw: &Value) -> Option<Self> {
        if matches!(raw["kind"].as_str(), Some("return_from_graveyard_to_hand" | "banish_from_graveyard" | "summon_from_graveyard")) {
            if !matches!(raw["target"].as_str(),Some("own_graveyard_card"|"all_own_graveyard_cards"|"random_own_graveyard_card")) {return None;}
            let mut data=raw.clone();
            let obj=data.as_object_mut()?;
            if obj.keys().any(|k|!matches!(k.as_str(),"kind"|"target"|"target_count"|"requires_full_target_count"|"card_id"|"cost_min"|"cost_max"|"card_type_filter"|"follower_only")){return None;}
            for (key,name) in [("cost_min","target_cost_min"),("cost_max","target_cost_max"),("card_type_filter","target_card_type_filter")]{
                if let Some(v)=obj.remove(key){obj.insert(name.into(),v);}
            }
            let follower=match obj.remove("follower_only"){Some(v)=>v.as_bool()?,None=>false};
            let mut op:Self=serde_json::from_value(data).ok()?;
            if op.target_count==Some(0)||op.target_cost_min.unwrap_or(0)<0||op.target_cost_max.unwrap_or(i64::MAX)<op.target_cost_min.unwrap_or(0){return None;}
            if follower || op.kind=="summon_from_graveyard" {
                if op.target_card_type_filter.as_deref().is_some_and(|t|t!="随从"){return None;}
                op.target_card_type_filter=Some("随从".into());
            }
            if !matches!(op.target_card_type_filter.as_deref(),None|Some("随从"|"法术"|"护符")){return None;}
            return Some(op);
        }
        if *raw
            == json!({"kind":"set_empty_deck_outcome","target":"own_leader","outcome":"victory"})
        {
            return serde_json::from_value(json!({"kind":"win_on_empty","target":"own_leader"}))
                .ok();
        }
        if *raw
            == json!({"kind":"destroy","target":"random_own_board","target_keyword_filter":"谢幕曲"})
        {
            let mut op: Self =
                serde_json::from_value(json!({"kind":"destroy","target":"random_own_board"}))
                    .ok()?;
            op.last_words_only = true;
            return Some(op);
        }
        if *raw
            == json!({"kind":"summon_from_hand","target":"own_hand","requires_target":true,"hand_filter":{"card_type":"随从"}})
        {
            return serde_json::from_value(raw.clone()).ok();
        }

        if *raw
            == json!({"kind":"heal_unit","target":"self","amount":{"type":"source_missing_health"}})
        {
            return serde_json::from_value(json!({"kind":"heal_full","target":"self"})).ok();
        }
        if *raw == json!({"kind":"replay_source_fanfare","target":"self"}) {
            return serde_json::from_value(raw.clone()).ok();
        }
        if *raw
            == json!({"kind":"destroy","target":"all_own_amulets","target_key":"destroyed_amulets","bind_successful_targets":true})
        {
            return serde_json::from_value(json!({"kind":"destroy","target":"all_own_amulets","target_key":"destroyed_amulets"})).ok();
        }
        if raw["amount"] == json!({"type":"bound_target_count","binding_key":"destroyed_amulets"})
            && matches!(raw["kind"].as_str(), Some("damage_unit" | "damage_leader"))
        {
            let mut val = raw.clone();
            val["amount"] = json!(1);
            let mut op = Self::parse(&val)?;
            op.count_key = Some("destroyed_amulets".into());
            return Some(op);
        }

        if raw["target_class_name_filter"] == "皇家护卫" && raw["target"] == "all_own_units" {
            let mut data = raw.clone();
            data.as_object_mut()?.remove("target_class_name_filter");
            data["target_class_id_filter"] = json!(2);
            if raw["candidate_extreme"] == "leftmost"
                && raw["kind"] == "grant_attacks_per_turn"
                && raw["amount"] == 2
            {
                data.as_object_mut()?.remove("candidate_extreme");
                let mut op: Self = serde_json::from_value(data).ok()?;
                op.leftmost_one = true;
                return Some(op);
            }
            return Self::parse(&data);
        }
        if raw["kind"] == "buff_unit"
            && *raw
                == json!({"kind":"buff_unit","target":"self","amount":{"type":"controller_destroyed_follower_base_attack_sum_this_turn","filter":{"card_type":"随从","tribe_name":"式神"}},"secondary_amount":{"type":"controller_destroyed_follower_base_health_sum_this_turn","filter":{"card_type":"随从","tribe_name":"式神"}}})
        {
            return serde_json::from_value(json!({"kind":"inherit_shikigami","target":"self"}))
                .ok();
        }
        if raw["kind"] == "grant_turn_end_ability"
            && raw["target_key"].is_string()
            && *raw
                == json!({"kind":"grant_turn_end_ability","target":"previous_target","target_key":raw["target_key"],"turn_end_ability_timing":"owner_turn","operations":[{"kind":"damage_leader","target":"own_leader","amount":1},{"kind":"damage_unit","target":"self","amount":2}]})
        {
            return serde_json::from_value(json!({"kind":"grant_curse","target":"previous_target","target_key":raw["target_key"]})).ok();
        }
        if raw["kind"] == "set_stats"
            && *raw
                == json!({"kind":"set_stats","target":"all_own_units","amount":{"type":"multiply","values":[{"type":"target_attack"},{"type":"constant","value":2}]},"secondary_amount":{"type":"multiply","values":[{"type":"target_health"},{"type":"constant","value":2}]}})
        {
            return serde_json::from_value(json!({"kind":"double_stats","target":"all_own_units"}))
                .ok();
        }
        if *raw
            == json!({"kind":"transform_board_from_random_own_deck","target":"all_own_units","card_type_filter":"随从"})
        {
            return serde_json::from_value(raw.clone()).ok();
        }
        if raw["candidate_extreme"] == "leftmost_two"
            && raw["kind"] == "buff_unit"
            && raw["target"] == "all_own_units"
        {
            let mut normalized = raw.clone();
            normalized.as_object_mut()?.remove("candidate_extreme");
            let mut op = Self::parse(&normalized)?;
            op.leftmost_two = true;
            return Some(op);
        }
        if raw["kind"] == "banish_deck_filtered" {
            let costs = raw["costs"]
                .as_array()?
                .iter()
                .map(Value::as_i64)
                .collect::<Option<Vec<_>>>()?;
            if *raw
                == json!({"kind":"banish_deck_filtered","target":"own_leader","costs":costs,"operations":[{"kind":"discard_evidence_damage","target":"own_leader","amount":8}],"use_base_cost":true})
            {
                let mut op: Self = serde_json::from_value(
                    json!({"kind":"discard_evidence_damage","target":"own_leader","amount":8}),
                )
                .ok()?;
                op.banish_costs = Some(costs);
                return Some(op);
            }
            if *raw
                != json!({"kind":"banish_deck_filtered","target":"own_leader","costs":costs,"operations":[{"kind":"distribute_damage","target":"all_enemy_units","amount":{"type":"distributed_value"}}]})
            {
                return None;
            }
            let mut op = Self::parse(
                &json!({"kind":"distribute_damage","target":"all_enemy_units","amount":1}),
            )?;
            op.banish_costs = Some(costs);
            return Some(op);
        }
        let mut data = raw.clone();
        if data["kind"] == "destroy"
            && data["target"] == "random_enemy_unit"
            && data["conditions"] == json!([{"type":"target_has_keyword","keyword":"守护"}])
            && data.get("target_keyword_filter").is_none()
        {
            data.as_object_mut()?.remove("conditions");
            data["target_keyword_filter"] = json!("守护");
        }
        // "魔煌のトリックスター・ラスティ": the Japanese text says all copies, including generated copies.
        let draw_all_named = if raw["kind"] == "draw_filtered"
            && raw["card_id_filter"] == 10022120
            && raw["amount"] == 3
        {
            data.as_object_mut()?.remove("card_id_filter");
            Some(10022120)
        } else {
            None
        };
        if raw["kind"] == "draw_filtered"
            && raw["deck_filter"] == json!({"card_type":"法术"})
            && raw.get("card_type_filter").is_none()
        {
            data.as_object_mut()?.remove("deck_filter");
            data["card_type_filter"] = json!("法术");
        }
        if raw["kind"] == "draw_filtered"
            && raw["cost_max"].is_i64()
            && raw.get("cost_max_filter").is_none()
        {
            let fields = data.as_object_mut()?;
            let maximum = fields.remove("cost_max")?;
            fields.insert("cost_max_filter".into(), maximum);
        }
        if raw["kind"] == "draw_filtered"
            && (raw["use_base_cost"] == true || raw.get("use_base_cost").is_none())
            && raw["cost_min"].is_i64()
            && raw.get("cost_min_filter").is_none()
        {
            let fields = data.as_object_mut()?;
            fields.remove("use_base_cost");
            let minimum = fields.remove("cost_min")?;
            fields.insert("cost_min_filter".into(), minimum);
        }
        if raw["kind"] == "heal_unit_and_leader"
            && raw["amount"] == json!({"type":"source_missing_health"})
        {
            data["amount"] = json!(0);
        } else if raw["kind"] == "heal_unit_and_leader" {
            return None;
        }
        let copy_source_stats = raw["kind"] == "set_stats"
            && raw["attack"] == json!({"type":"source_attack"})
            && raw["health"] == json!({"type":"source_health"});
        if copy_source_stats {
            data["attack"] = json!(0);
            data["health"] = json!(1);
        }
        if raw["kind"] == "summon_from_deck"
            && let Some(limit) = data.as_object_mut()?.remove("cost_max")
        {
            data["cost_max_filter"] = limit;
        }
        if raw["kind"] == "reanimate" && raw.get("target").is_none() {
            data["target"] = json!("own_leader");
        }
        if raw["kind"] == "grant_faith_mode_selection_bonus"
            && raw["amount"] == 1
            && raw["faith_id"] == "sham_nacha_entwining_faith"
        {
            return serde_json::from_value(raw.clone()).ok();
        }
        if raw["kind"] == "random_distribute" && raw["faith_id"] == "eld_crystals" {
            let key = raw["buckets"][0][0]["target_key"].as_str()?;
            let value = json!({"type":"distributed_value"});
            if raw["buckets"]
                != json!([[{"kind":"buff_unit","target":"previous_target","target_key":key,"amount":value,"secondary_amount":value}],[{"kind":"heal_leader","target":"own_leader","amount":value}],[{"kind":"damage_leader","target":"enemy_leader","amount":value}]])
            {
                return None;
            }
            return serde_json::from_value(json!({"kind":"random_distribute","target":"previous_target","target_key":key,"faith_id":"eld_crystals"})).ok();
        }
        if raw["kind"] == "grant_faith_ability" {
            let name = raw["faith_id"].as_str()?;
            let (ability, event, actions) = match name {
                "ancient_heavenspear" => (
                    "sasanid_evolve_leader_damage",
                    "follower_evolved",
                    json!([{"kind":"damage_leader","target":"enemy_leader","amount":1}]),
                ),
                "ancient_eldsword" => (
                    "yidmetra_enhance_allied_buff",
                    "card_enhanced",
                    json!([{"kind":"buff_unit","target":"all_own_units","amount":1,"secondary_amount":1}]),
                ),
                _ => return None,
            };
            if *raw
                != json!({"kind":"grant_faith_ability","target":"own_leader","faith_id":name,"ability_id":ability,"faith_trigger":event,"stacking":"allow","operations":actions})
            {
                return None;
            }
            return serde_json::from_value(
                json!({"kind":"grant_faith_ability","target":"own_leader","faith_id":name}),
            )
            .ok();
        }
        if raw["kind"] == "consume_faith" {
            let name = raw["faith_id"].as_str()?;
            let mut op:Self=serde_json::from_value(json!({"kind":"consume_faith","target":"own_leader","amount":raw["amount"],"faith_id":name})).ok()?;
            if op.amount <= 0 || raw["target"] != "own_leader" {
                return None;
            }
            op.branches = Some([
                raw["operations"]
                    .as_array()?
                    .iter()
                    .map(Self::parse)
                    .collect::<Option<_>>()?,
                vec![],
            ]);
            return Some(op);
        }
        if let Some(ids) = raw["card_ids"].as_array()
            && !ids.is_empty()
            && *raw
                == json!({"kind":"replace_deck","target":"own_leader","shuffle":true,"card_ids":ids})
        {
            let mut op: Self =
                serde_json::from_value(json!({"kind":"replace_deck","target":"own_leader"}))
                    .ok()?;
            op.replacement = ids.iter().map(Value::as_i64).collect::<Option<Vec<_>>>()?;
            return Some(op);
        }
        if *raw
            == json!({"kind":"add_leader_damage_modifier","target":"own_leader","amount":0,"damage_mode":"set_zero_if_positive","duration":"until_end_of_opponent_turn"})
        {
            return serde_json::from_value(json!({"kind":"protect_leader","target":"own_leader"}))
                .ok();
        }
        for (expected, kind) in [
            (
                json!({"kind":"buff_deck_cards","target":"own_leader","amount":1,"secondary_amount":1,"card_type_filter":"随从"}),
                "buff_deck_followers",
            ),
            (
                json!({"kind":"change_deck_cost","target":"own_leader","amount":3,"mode":"subtract","card_type_filter":"随从"}),
                "discount_deck_followers",
            ),
            (
                json!({"kind":"change_deck_cost","target":"own_leader","mode":"halve_round_up"}),
                "halve_deck_cost",
            ),
        ] {
            if *raw == expected {
                return serde_json::from_value(json!({"kind":kind,"target":"own_leader"})).ok();
            }
        }
        if raw["card_id"].is_i64()
            && *raw
                == json!({"kind":"transform","target":"random_own_hand","card_id":raw["card_id"],"amount":0,"mode":"set","duration":"until_end_of_turn","hand_filter":{"card_type":"法术"}})
        {
            return serde_json::from_value(json!({"kind":"transform_free_spell","target":"random_own_hand","card_id":raw["card_id"],"hand_filter":{"card_type":"法术"}})).ok();
        }
        let negative_source_attack = raw["kind"] == "buff_unit"
            && raw["secondary_amount"]
                == json!({"type":"negate","values":[{"type":"source_attack"}]});
        if negative_source_attack {
            data["secondary_amount"] = json!(0);
        }
        let health_key = if raw["kind"] == "damage_unit"
            && raw["amount"]["type"] == "bound_target_health"
            && raw["amount"].as_object()?.len() == 2
        {
            data["amount"] = json!(1);
            Some(raw["amount"]["binding_key"].as_str()?.to_owned())
        } else {
            None
        };
        let crest_target_count = raw["kind"] == "select_targets"
            && raw["target"] == "random_enemy_unit"
            && raw["target_count_expr"] == json!({"type":"controller_emblem_count"});
        if crest_target_count {
            data.as_object_mut()?.remove("target_count_expr");
        }
        let other_board_count = *raw
            == json!({"kind":"destroy","target":"random_enemy_unit","target_count_expr":{"type":"subtract","values":[{"type":"controller_board_count"},{"type":"constant","value":1}]}});
        if other_board_count {
            data.as_object_mut()?.remove("target_count_expr");
        }
        let combo_cost = raw["kind"] == "draw_filtered"
            && raw["cost_equals"] == json!({"type":"controller_combo"});
        if combo_cost {
            data.as_object_mut()?.remove("cost_equals");
        }
        let halve = data["amount"] == json!({"type":"half_opponent_max_health_rounded_up"})
            && raw["kind"] == "set_leader_max_health";
        if halve {
            data["amount"] = json!(1);
        }
        let fusion_names = data["amount"] == json!({"type":"source_fusion_distinct_name_count"})
            && matches!(data["kind"].as_str(), Some("damage_leader" | "damage_unit"));
        if fusion_names {
            data["amount"] = json!(1);
        }
        let boost_amount = if !matches!(
            data["kind"].as_str(),
            Some("damage_unit" | "distribute_damage")
        ) {
            None
        } else if data["amount"] == json!({"type":"source_spellboost_count"}) {
            Some(0)
        } else if data["amount"]
            == json!({"type":"add","values":[{"type":"constant","value":2},{"type":"source_spellboost_count"}]})
        {
            Some(2)
        } else {
            None
        };
        if boost_amount.is_some() {
            data["amount"] = json!(1);
        }
        let source_attack = data["amount"] == json!({"type":"source_attack"})
            && matches!(
                raw["kind"].as_str(),
                Some("spellboost_hand" | "distribute_damage" | "damage_unit")
            );
        if source_attack {
            data["amount"] = json!(1);
        }
        let use_source_cost =
            data["amount"] == json!({"type":"source_cost"}) && raw["kind"] == "damage_unit";
        if use_source_cost {
            data["amount"] = json!(1);
        }
        let mirror_amount = data["kind"] == "buff_unit"
            && data["amount"].is_object()
            && data["amount"] == data["secondary_amount"];
        if mirror_amount {
            data["secondary_amount"] = json!(0);
        }
        let expression = if data.get("amount").is_some_and(Value::is_object) {
            if !matches!(
                data["kind"].as_str()?,
                "reduce_countdown"
                    | "draw"
                    | "buff_unit"
                    | "heal_leader"
                    | "damage_leader"
                    | "damage_unit"
                    | "restore_mana"
                    | "distribute_damage"
            ) {
                return None;
            }
            let expr = serde_json::from_value(data["amount"].take()).ok()?;
            data["amount"] = json!(1);
            Some(expr)
        } else {
            None
        };
        let mut filters = vec![];
        if let Some(items) = data.get_mut("conditions").and_then(Value::as_array_mut) {
            items.retain(|item| {
                if let Ok(filter) = serde_json::from_value::<UnitFilter>(item.clone()) {
                    filters.push(filter);
                    false
                } else {
                    true
                }
            });
        }
        let mut op: Self = serde_json::from_value(data).ok()?;
        if op.exclude_attack_target && !(op.kind == "destroy" && op.target == "random_enemy_unit") {
            return None;
        }
        if !filters.is_empty()
            && !crest_target_count
            && !matches!(
                op.kind.as_str(),
                "damage_unit" | "buff_unit" | "destroy" | "banish" | "return_to_hand"
            )
        {
            return None;
        }
        op.filters = filters;
        if op.kind != "set_stats" && (op.attack.is_some() || op.health.is_some()) {
            return None;
        }
        op.copy_source_stats = copy_source_stats;
        op.fusion_names = fusion_names;
        op.halve_health = halve;
        op.negative_source_attack = negative_source_attack;
        op.health_key = health_key;
        op.crest_target_count = crest_target_count;
        op.other_board_count = other_board_count;
        op.combo_cost = combo_cost;
        op.draw_all_named = draw_all_named;
        op.mirror_amount = mirror_amount;
        op.expression = expression;
        op.use_source_cost = use_source_cost;
        op.source_attack = source_attack;
        op.boost_amount = boost_amount;
        if (matches!(op.kind.as_str(), "gain_emblem" | "remove_emblem")
            || (op.target == "all_own_emblems"
                && (op.kind != "increase_countdown" || op.emblem_id.is_some())))
            != op.emblem_id.is_some()
        {
            return None;
        }
        if op.kind != "add_attack_restriction" && op.restriction.is_some() {
            return None;
        }
        if !(op.kind == "change_cost"
            && (op.target == "all_enemy_hand"
                || op.target == "all_own_hand"
                    && op.duration.as_deref() == Some("until_end_of_turn")
                || (matches!(op.target.as_str(), "all_own_hand" | "own_hand")
                    && op.duration.as_deref() == Some("permanent"))))
            && op.kind != "add_attack_restriction"
            && !(op.kind == "add_keyword"
                && op.target == "self"
                && op.keyword.as_deref() == Some("潜行")
                && op.duration.as_deref() == Some("until_end_of_opponent_turn"))
            && let Some(duration) = &op.duration
            && (duration != "until_end_of_turn"
                || !matches!(op.kind.as_str(), "buff_unit" | "grant_attacks_per_turn")
                || op.secondary_amount != 0
                || (op.amount < 0 && op.kind != "buff_unit"))
        {
            return None;
        }
        if op.target_count.is_some_and(|n| {
            !(op.is_selected()
                || matches!(
                    op.target.as_str(),
                    "random_own_unit" | "random_enemy_unit" | "random_any_unit"
                ))
                || !(1..=10).contains(&n)
        }) {
            return None;
        }
        if let Some(extreme) = op.candidate_extreme {
            match op.target.as_str() {
                "all_leaders"
                    if matches!(extreme, Extreme::HighestHealth | Extreme::LowestHealth) => {}
                "all_units" | "all_own_units" | "all_enemy_units" | "random_own_unit"
                | "random_enemy_unit" | "enemy_unit" | "own_unit" | "any_unit" => {}
                _ => return None,
            }
        }
        if !(-40..=40).contains(&op.amount) || !(-40..=40).contains(&op.secondary_amount) {
            return None;
        }
        if (op.history_filter.is_some() || (op.distinct_card_names && op.kind != "draw_filtered"))
            && op.kind != "summon_destroyed_amulets"
            && op.kind != "copy_destroyed_followers_to_hand"
        {
            return None;
        }
        if op.target_tribe_id_filter.is_some() && op.target != "all_own_amulets" {
            return None;
        }
        if op.include_leader && op.kind != "distribute_damage" {
            return None;
        }
        if !op.keywords.is_empty() && op.kind != "add_random_keywords" {
            return None;
        }
        if op.keyword.is_some() && !matches!(op.kind.as_str(), "add_keyword" | "remove_keyword") {
            return None;
        }
        if op.target_key.is_some()
            && !(op.crest_target_count
                || op.target == "previous_target"
                || op.target == "random_own_unit"
                || matches!(
                    op.kind.as_str(),
                    "reanimate"
                        | "summon"
                        | "summon_exact_copy"
                        | "summon_from_deck"
                        | "draw_filtered"
                        | "draw"
                        | "add_card"
                        | "copy_random_enemy_deck_to_hand"
                )
                || op.is_selected())
        {
            return None;
        }
        if let Some(ability) = &op.deck_ability_filter {
            if op.kind != "draw_filtered" {
                return None;
            }
            match ability.as_str() {
                "毁灭" => op.deck_ability_filter = Some("必杀".into()),
                "融合" | "必杀" => {}
                _ => return None,
            }
        }
        if (op.deck_card_id_filter.is_some()
            || op.life_min_filter.is_some()
            || op.life_max_filter.is_some())
            && op.kind != "draw_filtered"
        {
            return None;
        }
        if op.kind != "summon_from_deck"
            && op.kind != "draw_filtered"
            && (op.card_type_filter.is_some()
                || op.class_id_filter.is_some()
                || op.cost_min_filter.is_some()
                || op.cost_max_filter.is_some())
        {
            return None;
        }
        if op.kind != "transform_deck_cards" && op.card_id_filter.is_some() {
            return None;
        }
        if !(op.kind == "select_targets" && op.target == "own_hand")
            && op.kind != "discard"
            && op.kind != "summon_hand_copy"
            && op.kind != "spellboost_hand"
            && op.kind != "transform"
            && op.kind != "buff_hand_card"
            && !(op.kind == "change_cost"
                && matches!(op.target.as_str(), "all_own_hand" | "own_hand"))
            && op.hand_filter.is_some()
        {
            return None;
        }
        if !matches!(
            op.kind.as_str(),
            "change_cost" | "copy_to_hand" | "add_card"
        ) && op.mode.is_some()
        {
            return None;
        }
        let ok = match (op.kind.as_str(), op.target.as_str()) {
            ("banish", "enemy_board") => op.filters.is_empty(),
            (
                "banish" | "destroy" | "return_to_hand",
                "own_board" | "enemy_board" | "any_board" | "all_board" | "all_own_board"
                | "all_enemy_board" | "all_own_amulets" | "all_enemy_amulets",
            ) => op.filters.is_empty() && op.target_key.is_none(),
            (
                "reduce_countdown" | "increase_countdown",
                "self" | "all_own_amulets" | "all_enemy_amulets" | "random_own_board"
                | "random_enemy_board",
            ) => op.amount > 0 && op.target_key.is_none(),
            ("heal_unit_and_leader", "self") => true,
            ("add_attack_restriction", "self") => {
                op.restriction.as_deref() == Some("cannot_attack")
                    && matches!(
                        op.duration.as_deref(),
                        Some("until_end_of_turn" | "until_end_of_opponent_turn" | "permanent")
                    )
            }
            ("add_attack_restriction", "attack_target") => {
                op.restriction.as_deref() == Some("cannot_attack")
                    && op.duration.as_deref() == Some("permanent")
            }
            ("grant_turn_end_destroy", "previous_target" | "enemy_unit") => matches!(
                op.turn_end_destroy_timing.as_deref(),
                Some("owner_turn" | "opponent_turn")
            ),
            ("grant_turn_end_banish", "attack_target" | "previous_target") => {
                op.turn_end_banish_timing.as_deref() == Some("owner_turn")
            }
            ("add_attack_restriction", "previous_target" | "enemy_unit") => {
                op.restriction.as_deref() == Some("cannot_attack")
                    && matches!(
                        op.duration.as_deref(),
                        Some("until_end_of_opponent_turn" | "permanent")
                    )
            }
            ("distribute_damage", "all_enemy_units") => op.amount > 0,
            ("remove_all_abilities", "previous_target" | "enemy_unit") => op.target_key.is_some(),
            ("add_leader_damage_modifier", "enemy_leader") => {
                *raw == json!({"kind":"add_leader_damage_modifier","target":"enemy_leader","amount":1})
            }
            (
                "banish_same_name" | "remove_last_words" | "buff_unit" | "damage_unit" | "destroy"
                | "banish",
                "previous_target",
            ) => op.filters.is_empty(),
            ("add_random_keywords", "self" | "previous_target") => {
                op.amount > 0
                    && op.amount as usize <= op.keywords.len()
                    && op.keywords.iter().all(|s| {
                        matches!(
                            s.as_str(),
                            "疾驰"
                                | "毁灭"
                                | "必杀"
                                | "威慑"
                                | "虹吸"
                                | "吸血"
                                | "灵气"
                                | "屏障"
                                | "守护"
                                | "突进"
                        )
                    })
            }
            ("remove_keyword", "self" | "enemy_unit") => op.keyword.as_deref() == Some("守护"),
            ("add_keyword", "enemy_unit") => op.keyword.as_deref() == Some("守护"),
            ("add_keyword", "self" | "own_unit") if op.keyword.as_deref() == Some("潜行") => true,
            ("add_keyword", "all_own_units" | "previous_target" | "self" | "own_unit") => matches!(
                op.keyword.as_deref(),
                Some(
                    "守护" | "突进" | "屏障" | "威慑" | "灵气" | "必杀" | "吸血" | "虹吸" | "疾驰"
                )
            ),
            ("summon_exact_copy", "self") => {
                op.amount == 0 && matches!(op.secondary_amount, 0 | -1)
            }
            ("copy_to_hand", "previous_target") => op.amount == 0,
            ("select_targets", "random_enemy_unit") => {
                op.crest_target_count && op.target_key.is_some()
            }
            ("select_targets", "any_board" | "enemy_unit" | "own_unit" | "own_hand") => {
                op.target_key.is_some()
            }
            ("shuffle_highest_destroyed", "own_leader") => true,
            ("summon_distinct_destroyed", "own_leader") => op.amount > 0,
            ("summon_destroyed_amulets", "own_leader") => {
                op.amount > 0
                    && op
                        .history_filter
                        .as_ref()
                        .and_then(|f| f.card_type.as_deref())
                        == Some("护符")
            }
            ("summon_from_deck", "own_leader") => {
                op.amount > 0 && matches!(op.card_type_filter.as_deref(), Some("随从" | "护符"))
            }
            ("summon_hand_copy", "own_hand") => {
                op.hand_filter.as_ref().and_then(|f| f.card_type.as_deref()) == Some("随从")
            }
            ("grant_effect_destroy_immunity", "previous_target") => op.target_key.is_some(),
            ("summon_copy", "previous_target" | "self") => true,
            ("destroy" | "damage_unit", "attack_target") => !op.requires_target,
            ("grant_attacks_per_turn", "self" | "own_unit") => (2..=3).contains(&op.amount),
            (
                "evolve_unit" | "super_evolve_unit",
                "random_own_unit" | "self" | "own_unit" | "all_own_units" | "previous_target",
            ) => true,
            ("add_union_burst_gauge", "all_own_hand") => op.amount == 1,
            ("spellboost_hand", "all_own_hand" | "own_hand") => op.amount > 0,
            ("copy_to_hand", "own_unit") => op.mode.as_deref() == Some("subtract") && op.amount > 0,
            ("copy_to_hand", "random_enemy_hand") => {
                op.amount >= 0 && matches!(op.mode.as_deref(), None | Some("subtract" | "add"))
            }
            ("change_cost", "all_own_hand")
                if op.duration.as_deref() == Some("until_end_of_turn") =>
            {
                matches!(op.mode.as_deref(), Some("add" | "subtract")) && op.amount > 0
            }
            ("change_cost", "all_enemy_hand") => {
                op.mode.as_deref() == Some("add")
                    && op.amount > 0
                    && op.duration.as_deref() == Some("until_end_of_opponent_turn")
            }
            ("change_cost", "previous_target") if op.mode.as_deref() == Some("add") => {
                op.amount > 0 && op.duration.is_none()
            }
            ("change_cost", "previous_target") if op.mode.as_deref() == Some("set") => {
                op.amount == 0 && raw["amount"] == 0 && op.duration.is_none()
            }
            ("change_cost", "all_own_hand" | "own_hand") if op.mode.as_deref() == Some("add") => {
                op.amount > 0 && op.duration.as_deref() == Some("permanent")
            }
            ("change_cost", "previous_target" | "all_own_hand" | "own_hand") => {
                op.mode.as_deref() == Some("subtract") && op.amount > 0
            }
            ("buff_hand_card", "previous_target") => op.hand_filter.is_none(),
            ("buff_hand_card", "all_enemy_hand" | "own_hand" | "all_own_hand") => {
                op.hand_filter.as_ref().and_then(|f| f.card_type.as_deref()) == Some("随从")
                    && op.target_key.is_none()
            }
            ("add_leader_barrier", "own_leader") => op.amount == 1,
            ("add_combo", "own_leader" | "enemy_leader") => op.amount > 0,
            ("draw", "enemy_leader") => op.amount > 0 && op.target_key.is_none(),
            ("redraw_hand", "own_leader") | ("return_to_deck" | "discard", "all_own_hand") => true,
            ("copy_random_enemy_deck_to_hand", "own_leader") => op.amount > 0,
            ("transform_deck_cards", "own_leader") => {
                op.card_id_filter.is_some() && op.card_id.is_some()
            }
            (
                "transform",
                "own_unit" | "enemy_unit" | "any_unit" | "all_units" | "any_board" | "all_own_hand"
                | "own_hand",
            ) => op.card_id.is_some() && op.target_key.is_none(),
            ("transform_hand_from_random_enemy_deck", "own_hand") => op.target_key.is_none(),
            ("return_to_deck" | "discard", "random_own_hand") => op.target_key.is_none(),
            ("return_to_deck", "own_hand") => op.target_key.is_none(),
            ("discard", "own_hand") => true,
            ("destroy", "random_any_unit") => op.exclude_source,
            ("change_leader_max_health", "enemy_leader" | "own_leader") => op.amount != 0,
            ("draw_summon_forest_follower", "own_leader") => true,
            ("remove_all_emblems", "all_leaders") => true,
            ("remove_emblem", "own_leader") => true,
            ("reduce_countdown" | "increase_countdown", "all_own_emblems") => {
                op.amount > 0 && op.amount <= 255
            }
            ("gain_emblem", "own_leader" | "enemy_leader") => true,
            ("banish_lowest_cost_hand" | "banish_deck_duplicates", "own_leader") => op.amount == 0,
            (
                "damage_unit",
                "all_enemy_units_and_leader"
                | "random_any_unit_or_leader"
                | "enemy_unit_or_leader"
                | "random_enemy_unit_or_leader",
            ) => {
                op.amount > 0
                    && op.target_count.is_none()
                    && op.target_key.is_none()
                    && op.filters.is_empty()
            }
            ("set_leader_max_health", "own_leader") => {
                *raw == json!({"kind":"set_leader_max_health","target":"own_leader","amount":1})
            }
            ("set_leader_max_health", "enemy_leader") => {
                halve
                    || *raw
                        == json!({"kind":"set_leader_max_health","target":"enemy_leader","amount":1})
            }
            ("destroy_same_name", "enemy_unit") => true,
            ("spend_mana", "own_leader") => (1..=10).contains(&op.amount),
            (
                "add_earth_sigils"
                | "add_shadows"
                | "reanimate"
                | "copy_destroyed_followers_to_hand"
                | "restore_evolution_points"
                | "restore_super_evolution_points"
                | "consume_evidence"
                | "copy_leftmost_hand_to_hand"
                | "draw_filtered"
                | "draw"
                | "restore_mana"
                | "change_max_mana",
                "own_leader",
            ) => op.amount > 0,
            ("set_stats", "all_enemy_units" | "enemy_unit" | "previous_target") => {
                (op.attack.is_some() || op.health.is_some())
                    && op.attack.is_none_or(|v| v >= 0)
                    && op.health.is_none_or(|v| v > 0)
            }
            ("heal_unit", "all_own_units" | "self" | "own_unit") => op.amount > 0,
            ("heal_leader" | "damage_leader", "own_leader" | "enemy_leader" | "all_leaders") => {
                op.amount > 0
            }
            ("summon", "enemy_leader")
            | ("add_card_to_deck" | "summon" | "add_card", "own_leader") => {
                op.card_id.is_some()
                    && ((op.mode.is_none() && !raw.as_object()?.contains_key("amount"))
                        || (op.kind == "add_card"
                            && op.mode.as_deref() == Some("set")
                            && raw["amount"].is_u64()))
            }
            (
                "damage_unit" | "buff_unit" | "destroy" | "banish" | "return_to_hand",
                "own_unit" | "enemy_unit" | "any_unit" | "self" | "all_enemy_units"
                | "all_own_units" | "all_units" | "random_enemy_unit" | "random_own_unit",
            ) => true,
            _ => false,
        };
        ok.then_some(op)
    }
    fn from_printed(c: &Card) -> Vec<Self> {
        c.fanfare_effects.iter().filter_map(|e|{
let (kind,target)=match e.kind{
"damage_enemy_leader"=>("damage_leader","enemy_leader"),
"damage_own_leader"=>("damage_leader","own_leader"),
"buff_self"=>("buff_unit","self"),
k=>(k,"own_leader"),
};
Self::parse(&json!({"kind":kind,"target":target,"amount":e.amount,"secondary_amount":e.secondary_amount}))
}).collect()
    }
}
#[derive(Debug, Clone, Default)]
pub struct Program {
    pub(crate) listener_flags: u32,
    pub end_invocation: bool,
    pub invoke_after: Option<u32>,
    pub bursts: BTreeMap<u32, (bool, bool)>,
    pub unplayable: bool,
    pub transforms: Vec<FusionResult>,
    pub fusion: Option<HandFilter>,
    pub draw_three: bool,
    pub rite_discount: bool,
    pub play_discount: bool,
    pub summon_discount: bool,
    pub forced_target: bool,
    pub copy_banished: bool,
    pub no_attack: bool,
    pub combo_discount: bool,
    pub spell_once: bool,
    pub spell_evolved: bool,
    pub act_discount: bool,
    pub opponent_filter: Option<HandFilter>,
    pub other_filter: Option<HandFilter>,
    pub once_summoned: bool,
    pub include_self: bool,
    pub owner_turn_only: bool,
    pub crystal: Option<u8>,
    pub accelerate: bool,
    pub enhancements: BTreeMap<u8, String>,
    pub emblems: BTreeMap<String, (Option<u8>, bool)>,
    pub events: BTreeMap<String, (HandFilter, bool, bool)>,
    pub damage_replace: Option<(i64, i64)>,
    pub destroy_immune: bool,
    pub activation_cost: Option<u8>,
    pub countdown: Option<u8>,
    pub leave_discount: bool,
    pub end_discount: bool,
    pub end_health_discount: Option<i32>,
    pub spell_countdown: u8,
    pub attack_limit: u8,
    pub ignores_ward: bool,
    pub banish_on_leave: bool,
    pub super_listener: Option<SuperListener>,
    pub crystal_reduction: bool,
    pub evidence_swap: bool,
    pub boost_buff: bool,
    pub tracks_spellboost: bool,
    pub boost_transform: Option<(i64, i64)>,
    pub boost_reduction: i64,
    pub triggers: BTreeMap<String, Vec<Op>>,
    pub keywords: BTreeSet<String>,
}
impl Program {
    fn add_emblem(&mut self, raw: &Value) -> Option<()> {
        let name = raw["id"].as_str()?;
        if raw.as_object()?.keys().any(|k| {
            !matches!(
                k.as_str(),
                "id" | "source_card_id"
                    | "stacking"
                    | "countdown"
                    | "passives"
                    | "triggers"
                    | "on_gain"
                    | "on_expire"
                    | "last_words"
            )
        }) {
            return None;
        }
        let timer = match raw.get("countdown") {
            None => None,
            Some(n) => Some(u8::try_from(n.as_u64()?).ok()?).filter(|n| *n > 0),
        };
        if raw.get("countdown").is_some() && timer.is_none() {
            return None;
        }
        let replace = match raw.get("stacking").and_then(Value::as_str) {
            None | Some("ignore" | "allow") => false,
            Some("replace") => true,
            _ => return None,
        };
        if self.emblems.insert(name.into(), (timer, replace)).is_some() {
            return None;
        }
        let mut add = |timing: &str, ops: &Value| -> Option<()> {
            let operations = ops
                .as_array()?
                .iter()
                .map(Op::parse)
                .collect::<Option<Vec<_>>>()?;
            if operations.iter().any(Op::needs_choice)
                || !Op::valid_bindings(&operations, &mut BTreeSet::new())
            {
                return None;
            }
            self.triggers
                .entry(format!("emblem:{name}:{timing}"))
                .or_default()
                .extend(operations);
            Some(())
        };
        if let Some(triggers) = raw.get("triggers") {
            for trigger in triggers.as_array()? {
                if timer.is_some()
                    && matches!(
                        trigger["trigger"].as_str(),
                        Some("card_played" | "card_fused")
                    )
                    && *trigger
                        == json!({"trigger":trigger["trigger"],"event_scope":"owner_event","event_filter":{"tribe_name":"财宝"},"operations":[{"kind":"reduce_countdown","target":"emblem_self","amount":1}]})
                {
                    add(
                        &format!("treasure_{}", trigger["trigger"].as_str()?),
                        &json!([{"kind":"reduce_countdown","target":"all_own_emblems","emblem_id":name,"amount":1}]),
                    )?;
                    continue;
                }
                if trigger["trigger"] == "card_drawn"
                    && trigger["event_scope"] == "owner_event"
                    && trigger["turn_scope"] == "owner_turn"
                    && trigger.as_object()?.len() == 5
                {
                    let costs = &trigger["event_filter"]["current_costs"];
                    if trigger["event_filter"].as_object()?.len() != 1 {
                        return None;
                    }
                    for n in costs.as_array()? {
                        add(
                            &format!("draw_cost_{}", n.as_u64()?),
                            &trigger["operations"],
                        )?;
                    }
                    continue;
                }
                if *trigger
                    == json!({"trigger":"card_played","event_scope":"owner_event","event_filter":{"card_type":"随从"},"operations":[{"kind":"grant_last_words","target":"event_source","operations":[{"kind":"summon_source_definition","target":"own_leader"}]},{"kind":"add_attack_restriction","target":"event_source","restriction":"cannot_attack","duration":"until_end_of_turn"}]})
                {
                    let key = format!("emblem:{name}:card_played");
                    self.events.insert(
                        key,
                        (
                            serde_json::from_value(trigger["event_filter"].clone()).ok()?,
                            false,
                            false,
                        ),
                    );
                    add(
                        "card_played",
                        &json!([{"kind":"grant_last_words","target":"self","operations":[{"kind":"summon_copy","target":"self"}]}, {"kind":"add_attack_restriction","target":"self","restriction":"cannot_attack","duration":"until_end_of_turn"}]),
                    )?;
                    continue;
                }
                if trigger["trigger"] == "turn_end"
                    && trigger["turn_scope"] == "opponent_turn"
                    && *trigger
                        == json!({"trigger":"turn_end","turn_scope":"opponent_turn","operations":trigger["operations"]})
                {
                    add("opponent_turn_end", &trigger["operations"])?;
                    continue;
                }

                if timer.is_some()
                    && *trigger
                        == json!({"trigger":"card_fused","operations":[{"kind":"reduce_countdown","target":"emblem_self","amount":1}],"turn_scope":"owner_turn","event_scope":"owner_event"})
                {
                    add(
                        "card_fused",
                        &json!([{"kind":"reduce_countdown","target":"all_own_emblems","emblem_id":name,"amount":1}]),
                    )?;
                    continue;
                }
                if *trigger
                    == json!({"trigger":"attack_declared","event_scope":"opponent_event","event_filter":{"keyword":"疾驰"},"conditions":[{"type":"not","conditions":[{"type":"attack_target_exists"}]}],"operations":[{"kind":"buff_unit","target":"event_source","amount":-3,"secondary_amount":0,"duration":"until_end_of_turn"}]})
                {
                    add(
                        "storm_face",
                        &json!([{"kind":"buff_unit","target":"self","amount":-3,"secondary_amount":0,"duration":"until_end_of_turn"}]),
                    )?;
                    continue;
                }
                if matches!(
                    trigger["trigger"].as_str(),
                    Some("leader_healed" | "amulet_activated")
                ) {
                    let event = trigger["trigger"].as_str()?;
                    let ops = &trigger["operations"];
                    let common = json!({"trigger":event,"turn_scope":"owner_turn","event_scope":"owner_event","operations":ops});
                    if *trigger == common && event == "amulet_activated" {
                        let steps = ops.as_array()?;
                        if steps.len() != 3 {
                            return None;
                        }
                        for (idx, step) in steps.iter().enumerate() {
                            let n = idx + 1;
                            let mut actions = step["then"].clone();
                            if *step
                                != json!({"kind":"conditional","target":"own_leader","conditions":[{"type":"emblem_activation_equals","value":n}],"then":actions,"else":[]})
                            {
                                return None;
                            }
                            if n == 3
                                && actions.as_array_mut()?.pop()?
                                    != json!({"kind":"remove_emblem","target":"own_leader","emblem_id":name})
                            {
                                return None;
                            }
                            add(&format!("{event}:{n}"), &actions)?;
                        }
                    } else {
                        let mut once = common;
                        once["once_per_turn"] = json!(true);
                        if *trigger != once {
                            return None;
                        }
                        add(event, ops)?;
                    }
                    continue;
                }
                if *trigger
                    == json!({"trigger":"attack_declared","event_scope":"owner_event","turn_scope":"owner_turn","conditions":[{"type":"source_super_evolved"},{"type":"attack_target_exists"}],"operations":[{"kind":"grant_attacks_per_turn","target":"event_source","amount":2,"duration":"until_end_of_turn"}]})
                {
                    add(
                        "super_attack_unit",
                        &json!([{"kind":"grant_attacks_per_turn","target":"self","amount":2,"duration":"until_end_of_turn"}]),
                    )?;
                    continue;
                }
                if matches!(
                    trigger["trigger"].as_str(),
                    Some("follower_summoned" | "card_played" | "attack_declared")
                ) {
                    if trigger.as_object()?.keys().any(|k| {
                        !matches!(
                            k.as_str(),
                            "trigger"
                                | "operations"
                                | "turn_scope"
                                | "event_scope"
                                | "event_filter"
                                | "once_per_turn"
                        )
                    }) || trigger["event_scope"] != "owner_event"
                        || trigger.get("turn_scope").is_some_and(|v| v != "owner_turn")
                    {
                        return None;
                    }
                    let enhanced = trigger["trigger"] == "card_played"
                        && trigger["event_filter"] == json!({"enhanced":true});
                    let filter: HandFilter = serde_json::from_value(if enhanced {
                        json!({})
                    } else {
                        trigger["event_filter"].clone()
                    })
                    .ok()?;
                    let timing = if enhanced {
                        "card_enhanced"
                    } else {
                        trigger["trigger"].as_str()?
                    };
                    let distinct = timing == "attack_declared" && trigger["once_per_turn"] == true;
                    let timing = if distinct {
                        "attack_declared_once"
                    } else {
                        timing
                    };
                    let key = format!("emblem:{name}:{timing}");
                    if self
                        .events
                        .insert(
                            key,
                            (
                                filter,
                                trigger.get("turn_scope").is_some(),
                                trigger["once_per_turn"] == true,
                            ),
                        )
                        .is_some()
                    {
                        return None;
                    }
                    let mut ops = trigger["operations"].clone();
                    for op in ops.as_array_mut()? {
                        if !(timing == "card_played"
                            && op["kind"] == "evolve_unit"
                            && op["target"] == "event_source")
                            && !(distinct && op["kind"] == "add_card")
                            && !(enhanced && op["kind"] == "summon")
                            && !matches!(
                                op["kind"].as_str(),
                                Some(
                                    "add_keyword"
                                        | "buff_unit"
                                        | "damage_leader"
                                        | "heal_leader"
                                        | "change_leader_max_health"
                                        | "draw"
                                )
                            )
                        {
                            return None;
                        }
                        if matches!(
                            timing,
                            "card_played"
                                | "follower_summoned"
                                | "attack_declared"
                                | "attack_declared_once"
                        ) && op["target"] == "event_source"
                        {
                            op["target"] = json!("self");
                        }
                    }
                    add(timing, &ops)?;
                    continue;
                }
                if trigger.as_object()?.keys().any(|k| {
                    !matches!(
                        k.as_str(),
                        "trigger" | "operations" | "turn_scope" | "conditions"
                    )
                }) || trigger.get("turn_scope").is_some_and(|s| s != "owner_turn")
                {
                    return None;
                }
                let timing = trigger["trigger"].as_str()?;
                if !matches!(timing, "turn_start" | "turn_end") {
                    return None;
                }
                if let Some(conditions) = trigger.get("conditions") {
                    add(
                        timing,
                        &json!([{"kind":"conditional","conditions":conditions,"then":trigger["operations"]}]),
                    )?;
                } else {
                    add(timing, &trigger["operations"])?;
                }
            }
        }
        if let Some(passives) = raw.get("passives") {
            if name != "milteo_luzen_truth"
                || *passives
                    != json!([
                        "suppress_follower_fanfare",
                        "suppress_follower_enhance",
                        "auto_evolve_played_followers"
                    ])
            {
                return None;
            }
            add(
                "card_played",
                &json!([{"kind":"evolve_unit","target":"self"}]),
            )?;
            self.events.insert(
                format!("emblem:{name}:card_played"),
                (
                    serde_json::from_value(json!({"card_type":"随从"})).ok()?,
                    false,
                    false,
                ),
            );
        }
        if let Some(ops) = raw.get("on_gain") {
            add("gain", ops)?;
        }
        for key in ["on_expire", "last_words"] {
            if let Some(ops) = raw.get(key) {
                add("expire", ops)?;
            }
        }
        Some(())
    }
}
impl Op {
    fn link_emblems(&mut self, id: i64, defs: &BTreeMap<String, (Option<u8>, bool)>) -> bool {
        if let Some(name) = &self.emblem_id {
            if !defs.contains_key(name) {
                return false;
            }
            self.emblem_source = id;
        }
        self.branches
            .iter_mut()
            .flatten()
            .flatten()
            .all(|child| child.link_emblems(id, defs))
            && self
                .modes
                .iter_mut()
                .all(|(_, ops)| ops.iter_mut().all(|child| child.link_emblems(id, defs)))
    }
}
impl RuleBook {
    pub fn compile(&self, repo: &Repository) -> BTreeMap<i64, Program> {
        let mut result = BTreeMap::new();
        let mut groups: BTreeMap<i64, Vec<(&str, &Value)>> = BTreeMap::new();
        for ((id, t), rule) in &self.triggers {
            groups.entry(*id).or_default().push((t, rule));
        }
        'cards: for c in repo.all_cards() {
            let id = c.card_id;
            if self.other.contains(&id) {
                continue;
            }
            let follower = c.card_type == "随从" && c.attack.is_some() && c.life.is_some();
            let amulet = c.card_type == "护符";
            if !amulet && !follower && c.card_type != "法术" {
                continue;
            }
            let declared = self.intrinsic.get(&id);
            let rules = groups.get(&id).map(Vec::as_slice).unwrap_or_default();
            if rules.is_empty()
                && !self.bursts.contains_key(&id)
                && !self.fusion.contains_key(&id)
                && (!follower
                    || (!matches!(c.support_level.as_str(), "basic" | "keyword")
                        && declared.is_none()
                        && !repo.keyword_tokens.contains(&id)
                        && !self.boost_reductions.contains_key(&id)
                        && !self.on_other.contains_key(&id)
                        && !self.board_reactions.contains_key(&id)
                        && !self.own_end.contains_key(&id)
                        && !self.act_board.contains_key(&id)
                        && !self.on_entry.contains_key(&id)
                        && !self.vanilla.contains(&id)))
            {
                continue;
            }
            let crystal = rules.iter().find_map(|(_, r)| {
                let [m] = r["play_modes"].as_array()?.as_slice() else {
                    return None;
                };
                if !follower || m["type"] != "crystallize" || m["resulting_card_type"] != "护符" {
                    return None;
                }
                u8::try_from(m["countdown"].as_u64()?)
                    .ok()
                    .filter(|n| *n > 0)
            });
            let mut p = Program {
                crystal_reduction: self.crystal_reduction.contains(&id),
                end_invocation: self.end_invocations.contains(&id),
                evidence_swap: self.evidence_swap.contains(&id),
                invoke_after: self.invocations.get(&id).copied(),
                boost_buff: self.boost_buff.contains(&id),
                boost_transform: self.boost_transform.get(&id).copied(),
                crystal,
                activation_cost: self.activation_cost.get(&id).copied(),
                spell_countdown: self.spell_countdown.get(&id).copied().unwrap_or(0),
                damage_replace: self.damage_replace.get(&id).copied(),
                destroy_immune: self.destroy_immune.contains(&id),
                attack_limit: self.attack_limits.get(&id).copied().unwrap_or(1),
                ignores_ward: self.ignores_ward.contains(&id),
                boost_reduction: self.boost_reductions.get(&id).copied().unwrap_or(0),
                banish_on_leave: self.banish_on_leave.contains(&id),
                ..Default::default()
            };
            if let Some(defs) = self.emblems.get(&id) {
                for raw in defs {
                    if p.add_emblem(raw).is_none() {
                        continue 'cards;
                    }
                }
            }
            let abilities = declared.unwrap_or(&c.ability_keywords);
            // Printed intrinsic keywords take precedence over text-derived keyword mentions.
            if let Some(raw) = self.super_events.get(&id) {
                let Some(listener) = SuperListener::parse(raw, id) else {
                    continue 'cards;
                };
                p.super_listener = Some(listener);
            }
            for kw in abilities {
                if kw == "信仰" && id == 90034330 {
                    continue;
                }
                if (kw == "信仰" || kw == "爆能强化") && self.faiths.contains_key(&id) {
                    continue;
                }
                if kw == "瞬念召唤" && (p.invoke_after.is_some() || p.end_invocation) {
                    continue;
                }
                if kw == "奥义" && self.bursts.contains_key(&id) {
                    continue;
                }
                // 水の理・ワムデュス grants Barrier only to other followers in its first mode.
                if id == 10434110 && kw == "屏障" {
                    continue;
                }
                if self.non_intrinsic.get(&id).is_some_and(|set| {
                    set.contains(kw)
                        || (kw == "必杀" && set.contains("毁灭"))
                        || (kw == "吸血" && set.contains("虹吸"))
                }) {
                    continue;
                }
                match kw.as_str() {
                    "虹吸" => {
                        p.keywords.insert("吸血".into());
                    }
                    "守护" | "突进" | "疾驰" | "必杀" | "吸血" | "威慑" | "灵气" | "屏障"
                    | "潜行" => {
                        p.keywords.insert(kw.clone());
                    }
                    "魔力增幅" => {}
                    "未来核心" if self.any_fused_board.contains_key(&id) => {}
                    "融合"
                        if p.triggers
                            .keys()
                            .any(|key| key.ends_with(":treasure_card_fused"))
                            || self.board_reactions.get(&id).is_some_and(|events| {
                                events
                                    .iter()
                                    .any(|(event, _)| event == "treasure_card_fused")
                            })
                            || self.fusion.contains_key(&id)
                            || self.any_fused_board.contains_key(&id)
                            || self.amulet_fused_board.contains_key(&id) => {}
                    "策动"
                        if matches!(id, 11022310 | 11023310 | 11032310)
                            || p.evidence_swap
                            || p.triggers
                                .keys()
                                .any(|key| key.contains(":amulet_activated"))
                            || self.act_board.contains_key(&id)
                            || self.act_hand.contains(&id) => {}
                    "策动" if (amulet || crystal.is_some()) && p.activation_cost.is_some() => {}
                    "倒数" if amulet || crystal.is_some() || !p.emblems.is_empty() => {}
                    "纹章" if !p.emblems.is_empty() => {}
                    "交战时" if rules.iter().any(|(t, _)| *t == "clash") => {}
                    "攻击时" if rules.iter().any(|(t, _)| *t == "attack") => {}
                    // The crest suppresses Enhance. The source follower has no Enhance mode.
                    "爆能强化" if id == 10554110 => {}
                    "爆能强化" if rules.iter().any(|(_, r)| r.get("play_modes").is_some()) => {}
                    "土之秘术" | "土之印" | "死灵术" | "亡者召还" | "模式" | "入场曲"
                    | "谢幕曲" | "进化时" | "超进化时" | "连击" | "协作" | "觉醒" =>
                        {}
                    _ => continue 'cards,
                }
            }
            for &(trigger, r) in rules {
                if !(matches!(
                    trigger,
                    "invoke"
                        | "fanfare"
                        | "evolve"
                        | "super_evolve"
                        | "self_evolved"
                        | "self_super_evolved"
                        | "last_words"
                        | "turn_start"
                        | "turn_end"
                        | "attack"
                        | "clash"
                ) && follower
                    || (crystal.is_some() && trigger == "activate")
                    || (amulet
                        && matches!(
                            trigger,
                            "countdown_expired"
                                | "last_words"
                                | "turn_end"
                                | "activate"
                                | "banished_from_board"
                        ))
                    || matches!(trigger, "play" | "discarded"))
                {
                    continue 'cards;
                }
                if let Some(n) = r.get("countdown") {
                    let Some(n @ 1..=40) = n.as_u64() else {
                        continue 'cards;
                    };
                    if !amulet || p.countdown.is_some_and(|v| u64::from(v) != n) {
                        continue 'cards;
                    }
                    p.countdown = Some(n as u8);
                }
                if r.as_object().unwrap().keys().any(|k| {
                    !matches!(
                        k.as_str(),
                        "card_id"
                            | "trigger"
                            | "operations"
                            | "play_modes"
                            | "countdown"
                            | "coverage"
                            | "implemented_text"
                            | "notes"
                            | "errata"
                            | "rule_version"
                    )
                }) {
                    continue 'cards;
                }
                // 腐臭のゾンビ loses only last words on the new copy, per the Japanese text.
                let mut operations = r["operations"].clone();
                // 天槍の深淵 explicitly requires 進化前, unlike レミラミ.
                if id == 90014330
                    && trigger == "play"
                    && operations
                        == json!([{"kind":"evolve_unit","target":"own_unit","requires_target":true}])
                {
                    operations[0]["target_evolved_filter"] = json!(false);
                }
                // "ノクターンジェネラル・エクセラ" counts only other followers.
                if id == 10253120
                    && trigger == "fanfare"
                    && operations[0]["amount"]
                        == json!({"type":"subtract","values":[{"type":"controller_board_count"},{"type":"constant","value":1}]})
                {
                    operations[0]["amount"]["values"][0]["filter"] = json!({"card_type":"随从"});
                }
                if trigger == "activate"
                    && operations[0]["kind"] == "select_targets"
                    && operations[0]["target"] == "own_hand"
                    && operations[1]["kind"] == "discard"
                    && operations[1]["target"] == "previous_target"
                    && operations[0]["target_key"].is_string()
                    && operations[0]["target_key"] == operations[1]["target_key"]
                    && operations[0].as_object().is_some_and(|m| m.len() == 3)
                    && operations[1].as_object().is_some_and(|m| m.len() == 3)
                {
                    operations.as_array_mut().unwrap().remove(0);
                    operations[0] = json!({"kind":"discard","target":"own_hand"});
                }
                if id == 10001210
                    && trigger == "activate"
                    && operations[0]["kind"] == "remove_keyword"
                    && operations[1]["kind"] == "destroy"
                {
                    operations.as_array_mut().unwrap().swap(0, 1);
                }
                if id == 10321120
                    && trigger == "last_words"
                    && operations[1]
                        == json!({"kind":"remove_all_abilities","target":"previous_target","target_key":"swordmasters_companion_return"})
                {
                    operations[1]["kind"] = json!("remove_last_words");
                }
                if id == 90051140
                    && trigger == "last_words"
                    && operations[1]
                        == json!({"kind":"remove_all_abilities","target":"previous_target","target_key":"replacement_zombie"})
                {
                    operations[1]["kind"] = json!("remove_last_words");
                }
                let Some(mut ops) = operations
                    .as_array()
                    .and_then(|a| a.iter().map(Op::parse).collect::<Option<Vec<_>>>())
                else {
                    continue 'cards;
                };
                // スパリゾートモンキー copies one card. The printed text specifies no cost change.
                if id == 10912120
                    && matches!(trigger, "fanfare" | "evolve")
                    && let [op] = ops.as_mut_slice()
                    && op.kind == "copy_to_hand"
                    && op.mode.is_none()
                    && op.amount == 1
                {
                    op.amount = 0;
                }
                if trigger == "attack"
                    && ops.iter().any(|o| {
                        o.needs_choice()
                            || !((o.kind == "damage_unit" && o.target == "attack_target")
                                || matches!(
                                    o.kind.as_str(),
                                    "summon"
                                        | "destroy"
                                        | "spellboost_hand"
                                        | "damage_leader"
                                        | "heal_unit"
                                        | "heal_leader"
                                        | "conditional"
                                        | "necromancy"
                                        | "evolve_unit"
                                        | "add_attack_restriction"
                                        | "grant_turn_end_banish"
                                )
                                || (matches!(o.kind.as_str(), "buff_unit" | "add_keyword")
                                    && o.target == "self"
                                    && o.secondary_amount >= 0))
                    })
                {
                    continue 'cards;
                }
                if follower
                    && matches!(trigger, "turn_end" | "turn_start")
                    && ops.iter().any(Op::needs_choice)
                {
                    continue 'cards;
                }
                if trigger == "activate"
                    && (ops.iter().filter(|op| op.is_selected()).count() > 1
                        || ops.iter().any(|op| {
                            op.needs_choice()
                                && op.modes.is_empty()
                                && (!op.is_selected()
                                    || op.target_count.unwrap_or(1) != 1
                                    || !op.conditions.is_empty())
                        }))
                {
                    continue 'cards;
                }
                if amulet
                    && ((!matches!(trigger, "activate" | "play")
                        && ops.iter().any(Op::needs_choice))
                        || ops.iter().any(|op| {
                            op.target == "self"
                                && !(trigger == "turn_end" && op.kind == "destroy"
                                    || trigger == "activate"
                                        && matches!(
                                            op.kind.as_str(),
                                            "destroy" | "reduce_countdown" | "increase_countdown"
                                        ))
                        }))
                {
                    continue 'cards;
                }
                if (matches!(trigger, "last_words" | "countdown_expired")
                    && ops.iter().any(Op::needs_choice))
                    || (trigger == "play" && follower && !ops.is_empty())
                {
                    continue 'cards;
                }
                if !Op::valid_bindings(&ops, &mut BTreeSet::new()) {
                    continue 'cards;
                }
                if let Some(raw_modes) = r.get("play_modes") {
                    if !matches!(trigger, "play" | "fanfare" | "last_words") {
                        continue 'cards;
                    }
                    let Some(modes) = raw_modes.as_array() else {
                        continue 'cards;
                    };
                    for mode in modes {
                        if mode["type"] == "accelerate" && follower && modes.len() == 1 {
                            p.accelerate = true;
                        }
                        if (mode["type"] != "enhance" && !p.accelerate && crystal.is_none())
                            || mode.as_object().is_none_or(|m| {
                                m.keys().any(|k| {
                                    !matches!(
                                        k.as_str(),
                                        "type"
                                            | "cost"
                                            | "id"
                                            | "operations"
                                            | "replace_base_operations"
                                    ) && !(crystal.is_some()
                                        && matches!(
                                            k.as_str(),
                                            "resulting_card_type" | "countdown"
                                        ))
                                })
                            })
                        {
                            continue 'cards;
                        }
                        let (Some(cost @ 0..=10), Some(name), Some(extra)) = (
                            mode["cost"].as_u64(),
                            mode["id"].as_str(),
                            mode["operations"].as_array(),
                        ) else {
                            continue 'cards;
                        };
                        if mode
                            .get("replace_base_operations")
                            .is_some_and(|v| !v.is_boolean())
                        {
                            continue 'cards;
                        }
                        if trigger == "last_words" && mode["type"] != "enhance" {
                            continue 'cards;
                        }
                        let mut combined = if trigger == "last_words"
                            || p.accelerate
                            || crystal.is_some()
                            || mode["replace_base_operations"] == true
                        {
                            vec![]
                        } else {
                            ops.clone()
                        };
                        for raw in extra {
                            let Some(op) = Op::parse(raw) else {
                                continue 'cards;
                            };
                            combined.push(op);
                        }
                        if !Op::valid_bindings(&combined, &mut BTreeSet::new())
                            || p.enhancements.insert(cost as u8, name.into()).is_some()
                            || p.triggers
                                .insert(format!("mode:{name}"), combined)
                                .is_some()
                        {
                            continue 'cards;
                        }
                    }
                }
                p.triggers.insert(trigger.into(), ops);
            }
            // A spellboost provider or selector need not consume boosts itself.
            fn reads_count(c: &Condition) -> bool {
                match c {
                    Condition::SourceSpellboostCountAtLeast { .. } => true,
                    Condition::Not { conditions } => conditions.iter().any(reads_count),
                    _ => false,
                }
            }
            p.tracks_spellboost = p.boost_buff
                || p.boost_transform.is_some()
                || p.boost_reduction > 0
                || p.triggers.values().flatten().any(|op| {
                    op.boost_amount.is_some() || op.conditions.iter().any(reads_count)
                });
            if abilities.contains("魔力增幅")
                && !p.tracks_spellboost
                && !matches!(id, 10131310 | 10931120)
            {
                continue;
            }
            if p.activation_cost.is_some()
                != p.triggers
                    .get("activate")
                    .is_some_and(|ops| !ops.is_empty())
            {
                continue;
            }
            if (amulet
                && !p.triggers.get("play").is_some_and(|ops| {
                    ops.iter().any(|op| {
                        op.kind == "destroy" && op.target == "own_board" && op.exclude_source
                    })
                })
                && !self.unplayable.contains(&id)
                && p.countdown.is_none()
                && !p.triggers.contains_key("turn_end")
                && !self.on_other.contains_key(&id)
                && !self.any_fused_board.contains_key(&id)
                && (p.activation_cost.is_none() || abilities.contains("倒数")))
                || (!amulet && !follower && !p.triggers.contains_key("play"))
            {
                continue;
            }
            if follower && !c.fanfare_effects.is_empty() && !p.triggers.contains_key("fanfare") {
                let ops = Op::from_printed(c);
                if ops.len() != c.fanfare_effects.len() {
                    continue;
                }
                p.triggers.insert("fanfare".into(), ops);
            }
            if let Some(raw) = self.end_sequence.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if ops.iter().any(Op::needs_choice) {
                    continue;
                }
                p.triggers.insert("end_sequence".into(), ops);
            }
            if let Some(raw) = self.banish_board.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if !Op::valid_bindings(&ops, &mut BTreeSet::new())
                    || ops.iter().any(|o| {
                        o.needs_choice()
                            || !matches!(
                                o.kind.as_str(),
                                "summon" | "buff_unit" | "add_keyword" | "heal_leader"
                            )
                    })
                {
                    continue;
                }
                p.triggers.insert("own_board_banished".into(), ops);
            }
            p.unplayable = self.unplayable.contains(&id);
            if let Some(filter) = self.fusion.get(&id) {
                let Ok(parsed) = serde_json::from_value(filter["material_filter"].clone()) else {
                    continue;
                };
                p.fusion = Some(parsed);
                if let Some(results) = filter.get("transform_results") {
                    let Ok(list) = serde_json::from_value(results.clone()) else {
                        continue;
                    };
                    p.transforms = list;
                }
            }
            if let Some(raw) = self.any_fused_board.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if ops.iter().any(Op::needs_choice) {
                    continue;
                }
                p.triggers.insert("any_fused".into(), ops);
            }
            if let Some(raw) = self.amulet_fused_board.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if ops.iter().any(Op::needs_choice) {
                    continue;
                }
                p.triggers.insert("amulet_fused".into(), ops);
            }
            if let Some(raw) = self.fused_events.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if p.fusion.is_none() || ops.iter().any(Op::needs_choice) {
                    continue;
                }
                let mut ops = ops;
                // 最凶の収容 lists healing below the fusion text separator.
                if id == 11073310 && ops.len() == 2 && ops[1].kind == "heal_leader" {
                    p.triggers.get_mut("play").unwrap().insert(0, ops.remove(1));
                }
                p.triggers.insert("card_fused".into(), ops);
            }
            p.draw_three = self.draw_three.contains(&id);
            if let Some(raw) = self.draw_board.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if ops.iter().any(|o| {
                    o.needs_choice() || !matches!(o.kind.as_str(), "damage_unit" | "add_keyword")
                }) {
                    continue;
                }
                p.triggers.insert("card_drawn".into(), ops);
            }
            p.rite_discount = self.rite_discount.contains(&id);
            p.play_discount = self.play_discount.contains(&id);
            p.summon_discount = self.summon_discount.contains(&id);
            p.forced_target = self.forced_target.contains(&id);
            p.copy_banished = self.copy_banished.contains(&id);
            p.no_attack = self.no_attack.contains(&id);
            p.combo_discount = self.combo_discount.contains(&id);
            if let Some(raw) = self.own_end.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if ops.iter().any(|o| {
                    o.needs_choice()
                        || !matches!(
                            o.kind.as_str(),
                            "summon" | "add_card" | "heal_leader" | "heal_unit" | "add_keyword"
                        )
                }) {
                    continue;
                }
                p.triggers
                    .entry("turn_ended".into())
                    .or_default()
                    .extend(ops);
            }
            if let Some(raw) = self.heal_board.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if ops.iter().any(|o| {
                    o.needs_choice()
                        || !matches!(o.kind.as_str(), "summon" | "evolve_unit" | "destroy")
                }) {
                    continue;
                }
                p.triggers.insert("leader_healed".into(), ops);
            }
            if let Some(listener) = self.spell_board.get(&id) {
                let Some(ops) = listener["operations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(Op::parse)
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                if ops.iter().any(Op::needs_choice) {
                    continue;
                }
                p.spell_once = listener["once_per_turn"] == true;
                p.spell_evolved = listener.get("conditions").is_some();
                p.triggers.insert("spell_played".into(), ops);
            }
            p.act_discount = self.act_hand.contains(&id);
            if let Some(raw) = self.act_board.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if ops.iter().any(|o| {
                    o.needs_choice()
                        || !matches!(
                            o.kind.as_str(),
                            "buff_unit" | "damage_unit" | "heal_leader" | "add_keyword"
                        )
                }) {
                    continue;
                }
                p.triggers.insert("amulet_activated".into(), ops);
            }
            if let Some(listener) = self.on_other.get(&id) {
                let opposing = listener["event_scope"] == "opponent_event";
                if opposing
                    && (listener["source_relation"] != "any"
                        || listener.get("turn_scope").is_some())
                {
                    continue;
                }
                let Ok(filter) =
                    serde_json::from_value::<HandFilter>(listener["event_filter"].clone())
                else {
                    continue;
                };
                let Some(raw) = listener["operations"].as_array() else {
                    continue;
                };
                let Some(ops) = raw
                    .iter()
                    .map(|value| {
                        let mut op = value.clone();
                        if op["kind"] == "earth_rite"
                            && op["operations"]
                                == json!([{"kind":"evolve_unit","target":"event_source"}])
                        {
                            op["operations"][0]["target"] = json!("self");
                            let mut rite = Op::parse(&op)?;
                            rite.use_event_source = true;
                            return Some(rite);
                        }
                        if op["target"] == "event_source" {
                            op["target"] = json!("self");
                        }
                        let mut parsed = Op::parse(&op)?;
                        parsed.use_event_source = value["target"] == "event_source";
                        Some(parsed)
                    })
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                if ops.is_empty()
                    || ops.iter().any(|op| {
                        !matches!(
                            op.kind.as_str(),
                            "heal_leader"
                                | "damage_leader"
                                | "damage_unit"
                                | "add_keyword"
                                | "buff_unit"
                                | "spellboost_hand"
                                | "evolve_unit"
                                | "destroy"
                                | "add_attack_restriction"
                                | "earth_rite"
                        ) || (op.kind == "earth_rite" && !op.use_event_source)
                            || op.needs_choice()
                    })
                {
                    continue;
                }
                p.once_summoned = listener["once_per_turn"] == true;
                p.include_self = listener["source_relation"] == "any";
                p.owner_turn_only = listener["turn_scope"] == "owner_turn";
                if opposing {
                    p.opponent_filter = Some(filter);
                    p.triggers.insert("opponent_summoned".into(), ops);
                } else {
                    p.other_filter = Some(filter);
                    p.triggers.insert("other_summoned".into(), ops);
                }
            }
            p.leave_discount = self.leave_discount.contains(&id);
            p.end_discount = self.end_discount.contains(&id);
            p.end_health_discount = self.end_health_discount.get(&id).copied();
            if let Some(events) = self.board_reactions.get(&id) {
                for (name, raw) in events {
                    let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                        continue 'cards;
                    };
                    if ops.iter().any(Op::needs_choice) {
                        continue 'cards;
                    }
                    p.triggers.entry(name.clone()).or_default().extend(ops);
                }
            }
            if let Some(raw) = self.on_entry.get(&id) {
                let Some(ops) = raw.iter().map(Op::parse).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if !follower
                    || ops.iter().any(Op::needs_choice)
                    || !Op::valid_bindings(&ops, &mut BTreeSet::new())
                {
                    continue;
                }
                p.triggers.insert("entered".into(), ops);
            }
            if self.opponent_end_destroy.contains(&id) && follower {
                p.triggers.insert(
                    "opponent_turn_end".into(),
                    vec![
                        Op::parse(&json!({"kind":"destroy","target":"self"}))
                            .expect("self destruction"),
                    ],
                );
            }
            if let Some(bursts) = self.bursts.get(&id) {
                for raw in bursts {
                    let threshold = match raw["kind"].as_str() {
                        Some("union_burst") => 10,
                        Some("super_skybound_art") => 15,
                        _ => continue 'cards,
                    };
                    let Some(ops) = raw["operations"]
                        .as_array()
                        .and_then(|v| v.iter().map(Op::parse).collect::<Option<Vec<_>>>())
                    else {
                        continue 'cards;
                    };
                    if ops
                        .iter()
                        .any(|op| op.needs_choice() && op.kind != "target_exists")
                        || !Op::valid_bindings(&ops, &mut BTreeSet::new())
                    {
                        continue 'cards;
                    }
                    if p.bursts
                        .insert(
                            threshold,
                            (
                                raw["replace_base_operations"] == true,
                                raw["replace_lower_bursts"] == true,
                            ),
                        )
                        .is_some()
                    {
                        continue 'cards;
                    }
                    p.triggers.insert(format!("burst:{threshold}"), ops);
                }
                if !p.enhancements.is_empty() {
                    continue 'cards;
                }
            }
            // Rusty's printed Japanese effect grants Storm only to copies drawn on super evolution.
            if id == 10022120 {
                p.keywords.remove("突进");
            }
            if matches!(id, 10442120 | 10474110) {
                p.keywords.remove("疾驰");
            }
            if !p
                .triggers
                .values_mut()
                .flatten()
                .all(|op| op.link_emblems(id, &p.emblems))
            {
                continue;
            }
            p.listener_flags = super::board_trigger::flags(&p);
            result.insert(id, p);
        }
        // A producer is not playable if any reachable token is unsupported.
        loop {
            let invalid = result
                .iter()
                .filter(|(_, p)| {
                    p.boost_transform
                        .is_some_and(|(_, id)| !result.contains_key(&id))
                        || p.transforms
                            .iter()
                            .any(|t| !result.contains_key(&t.card_id))
                        || p.triggers
                            .values()
                            .flatten()
                            .any(|op| op.missing_dependency(repo, &result))
                })
                .map(|(&id, _)| id)
                .collect::<Vec<_>>();
            if invalid.is_empty() {
                break;
            }
            for id in invalid {
                result.remove(&id);
            }
        }
        result
    }
    pub fn eligible(&self, repo: &Repository) -> BTreeSet<i64> {
        self.compile(repo)
            .keys()
            .copied()
            .filter(|id| repo.get(*id).unwrap().initial_eligible())
            .collect()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FusionResult {
    pub card_id: i64,
    #[serde(default = "retain_materials")]
    pub preserve_fused_materials: bool,
    pub min_total_material_cost: Option<i64>,
    pub max_total_material_cost: Option<i64>,
    pub min_distinct_material_cards: Option<usize>,
}

fn retain_materials() -> bool {
    true
}

#[derive(Clone, Debug)]
pub enum SuperListener {
    Discount(i64),
    Set(i64),
    FreeOnThree,
    OpponentKeyword(String),
    BuffPair,
}
impl SuperListener {
    fn parse(raw: &Value, id: i64) -> Option<Self> {
        let mut value = raw.clone();
        let ops = value.as_object_mut()?.remove("operations")?;
        let base = json!({"card_id":id,"event":"follower_super_evolved","event_scope":"owner_event","zone":"hand"});
        if value
            == json!({"card_id":id,"event":"follower_super_evolved","event_scope":"owner_event","zone":"board","source_relation":"other"})
            && ops
                == json!([{"kind":"buff_unit","target":"event_source","amount":2},{"kind":"buff_unit","target":"self","amount":2}])
        {
            return Some(Self::BuffPair);
        }
        if value["event_scope"] == "opponent_event" {
            value["event_scope"] = json!("owner_event");
            let key = ops[0]["keyword"].as_str()?;
            if value == base
                && matches!(key, "疾驰" | "必杀")
                && ops == json!([{"kind":"add_keyword","target":"self","keyword":key}])
            {
                return Some(Self::OpponentKeyword(key.into()));
            }
            return None;
        }
        if value["source_relation"] == "any" {
            value.as_object_mut()?.remove("source_relation");
        }
        if value["turn_scope"] == "owner_turn"
            && value["event_filter"] == json!({"card_type":"随从","cost_min":3,"cost_max":3})
        {
            value.as_object_mut()?.remove("turn_scope");
            value.as_object_mut()?.remove("event_filter");
            return (value==base&&ops==json!([{"kind":"change_cost","target":"self","amount":0,"mode":"set","duration":"until_end_of_turn"}])).then_some(Self::FreeOnThree);
        }
        let n = ops[0]["amount"].as_i64()?;
        let mode = ops[0]["mode"].as_str()?;
        if value != base
            || ops != json!([{"kind":"change_cost","target":"self","amount":n,"mode":mode}])
        {
            return None;
        }
        match mode {
            "set" => Some(Self::Set(n)),
            "subtract" => Some(Self::Discount(n)),
            _ => None,
        }
    }
}
