//! Index all source entries. Only compile operations whose entire card is supported.
use crate::Repository;
pub(crate) mod board_trigger;
pub mod compiler;
mod validation;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default)]
pub struct RuleBook {
    triggers: BTreeMap<(i64, String), Value>,
    other: BTreeSet<i64>,
    banish_on_leave: BTreeSet<i64>,
    emblems: BTreeMap<i64, Vec<Value>>,
    unplayable: BTreeSet<i64>,
    fusion: BTreeMap<i64, Value>,
    leave_discount: BTreeSet<i64>,
    end_discount: BTreeSet<i64>,
    end_health_discount: BTreeMap<i64, i32>,
    board_reactions: BTreeMap<i64, Vec<(String, Vec<Value>)>>,
    any_fused_board: BTreeMap<i64, Vec<Value>>,
    amulet_fused_board: BTreeMap<i64, Vec<Value>>,
    fused_events: BTreeMap<i64, Vec<Value>>,
    end_sequence: BTreeMap<i64, Vec<Value>>,
    banish_board: BTreeMap<i64, Vec<Value>>,
    draw_board: BTreeMap<i64, Vec<Value>>,
    draw_three: BTreeSet<i64>,
    rite_discount: BTreeSet<i64>,
    play_discount: BTreeSet<i64>,
    summon_discount: BTreeSet<i64>,
    own_end: BTreeMap<i64, Vec<Value>>,
    combo_discount: BTreeSet<i64>,
    forced_target: BTreeSet<i64>,
    copy_banished: BTreeSet<i64>,
    no_attack: BTreeSet<i64>,
    heal_board: BTreeMap<i64, Vec<Value>>,
    spell_board: BTreeMap<i64, Value>,
    act_board: BTreeMap<i64, Vec<Value>>,
    super_events: BTreeMap<i64, Value>,
    evidence_swap: BTreeSet<i64>,
    act_hand: BTreeSet<i64>,
    on_other: BTreeMap<i64, Value>,
    on_entry: BTreeMap<i64, Vec<Value>>,
    activation_cost: BTreeMap<i64, u8>,
    spell_countdown: BTreeMap<i64, u8>,
    attack_limits: BTreeMap<i64, u8>,
    ignores_ward: BTreeSet<i64>,
    damage_replace: BTreeMap<i64, (i64, i64)>,
    destroy_immune: BTreeSet<i64>,
    crystal_reduction: BTreeSet<i64>,
    pub(crate) faiths: BTreeMap<i64, String>,
    end_invocations: BTreeSet<i64>,
    invocations: BTreeMap<i64, u32>,
    bursts: BTreeMap<i64, Vec<Value>>,
    boost_buff: BTreeSet<i64>,
    boost_transform: BTreeMap<i64, (i64, i64)>,
    boost_reductions: BTreeMap<i64, i64>,
    non_intrinsic: BTreeMap<i64, BTreeSet<String>>,
    opponent_end_destroy: BTreeSet<i64>,
    intrinsic: BTreeMap<i64, BTreeSet<String>>,
    vanilla: BTreeSet<i64>,
    pub(crate) reductions: BTreeMap<i64, i64>,
    sections: BTreeMap<String, usize>,
    files: usize,
}
impl RuleBook {
    pub fn load(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let mut book = Self::default();
        let known_cards = validation::sibling_card_ids(path)?;
        let mut crest_listeners = Vec::new();
        let mut paths = fs::read_dir(path)?
            .map(|e| e.map(|v| v.path()))
            .collect::<Result<Vec<_>, _>>()?;
        paths.sort();
        for file in paths
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
        {
            let mut data: Value = serde_json::from_slice(&fs::read(&file)?)?;
            if data.is_array() {
                data = json!({"rules":data});
            }
            validation::validate(&data, &file, known_cards.as_ref())?;
            book.files += 1;
            for (section, group) in data.as_object().ok_or("invalid rule file")? {
                if matches!(section.as_str(), "description" | "_note" | "notes") {
                    continue;
                }
                let entries = group
                    .as_array()
                    .ok_or_else(|| format!("invalid {section} in {}", file.display()))?;
                *book.sections.entry(section.clone()).or_default() += entries.len();
                for e in entries {
                    let id = e["card_id"]
                        .as_i64()
                        .or_else(|| e["source_card_id"].as_i64())
                        .ok_or_else(|| format!("no card ID for {section} in {}", file.display()))?;
                    if section == "faiths"
                        && let Some(name) = e["id"].as_str()
                    {
                        if name == "eld_crystals"
                            && e["initial_value"] == 0
                            && e["triggers"]
                                == json!([{"trigger":"follower_summoned","amount":1,"event_filter":{"card_id":10631110}}])
                        {
                            book.faiths.insert(id, name.to_owned());
                            continue;
                        }
                        let trigger = match name {
                            "sham_nacha_entwining_faith" => "mode_selected",
                            "ancient_tome" => "amulet_destroyed",
                            "ancient_heavenspear" => "follower_evolved",
                            "ancient_eldsword" => "card_enhanced",
                            _ => "",
                        };
                        if e["initial_value"] == 0
                            && e["triggers"] == json!([{"trigger":trigger,"amount":1}])
                        {
                            book.faiths.insert(id, name.to_owned());
                            continue;
                        }
                    }
                    if section == "invocations"
                        && *e
                            == json!({"card_id":id,"trigger":"turn_end","conditions":[{"type":"played_cost_range","value":8}]})
                    {
                        book.end_invocations.insert(id);
                        continue;
                    }
                    if section == "invocations"
                        && let Some(n) = e["conditions"][0]["value"]
                            .as_u64()
                            .and_then(|n| u32::try_from(n).ok())
                        && *e
                            == json!({"card_id":id,"trigger":"turn_start","conditions":[{"type":"controller_evolutions_this_match_at_least","value":n}]})
                    {
                        book.invocations.insert(id, n);
                        continue;
                    }
                    if section == "union_bursts" {
                        book.bursts.entry(id).or_default().push(e.clone());
                        continue;
                    }
                    if section == "emblems" {
                        book.emblems.entry(id).or_default().push(e.clone());
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && ops.len() == 3
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"amulet_destroyed","event_scope":"owner_event","activation_cycle_length":3,"operations":ops})
                        && ops.iter().enumerate().all(|(i, op)| {
                            op["conditions"]
                                == json!([{"type":"listener_activation_count_equals","value":i+1}])
                        })
                    {
                        for (i, mut op) in ops.iter().cloned().enumerate() {
                            op.as_object_mut().unwrap().remove("conditions");
                            book.board_reactions
                                .entry(id)
                                .or_default()
                                .push((format!("amulet_cycle:{i}"), vec![op]));
                        }
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"event":"card_banished","event_scope":"opponent_event","zone":"board","turn_scope":"owner_turn","event_filter":{"card_type":"随从"},"operations":[{"kind":"summon_event_definition","target":"own_leader"}]})
                    {
                        book.copy_banished.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"follower_summoned","event_scope":"owner_event","source_relation":"self","operations":[{"kind":"add_attack_restriction","target":"self","restriction":"cannot_attack"}]})
                    {
                        book.no_attack.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"follower_summoned","event_scope":"owner_event","event_filter":{"card_type":"随从","tribe_name":"士兵"},"operations":[{"kind":"heal_leader","target":"own_leader","amount":1}]})
                    {
                        let mut listener = e.clone();
                        listener["source_relation"] = json!("any");
                        if book.on_other.insert(id, listener).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"follower_summoned","event_scope":"owner_event","source_relation":"any","event_filter":{"card_type":"随从","tribe_name":"人偶"},"once_per_turn":true,"operations":[{"kind":"add_keyword","target":"event_source","keyword":"必杀"}]})
                    {
                        let mut listener = e.clone();
                        listener["turn_scope"] = json!("owner_turn");
                        if book.on_other.insert(id, listener).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"follower_destroyed","event_scope":"owner_event","source_relation":"other","event_filter":{"card_type":"随从","keyword":"守护"},"operations":ops})
                    {
                        book.board_reactions
                            .entry(id)
                            .or_default()
                            .push(("ward_destroyed".into(), ops.clone()));
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"turn_ended","event_scope":"owner_event","operations":[{"kind":"change_cost","target":"self","mode":"subtract","amount":1}]})
                    {
                        book.end_discount.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"follower_stats_decreased","event_scope":"opponent_event","turn_scope":"owner_turn","source_relation":"any","event_filter":{"card_type":"随从"},"once_per_turn":true,"operations":[{"kind":"heal_leader","target":"own_leader","amount":1}]})
                    {
                        book.board_reactions.entry(id).or_default().push((
                            "enemy_life_reduced".into(),
                            e["operations"].as_array().unwrap().clone(),
                        ));
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"amulet_activated","event_scope":"owner_event","source_relation":"any","operations":[{"kind":"change_cost","target":"self","mode":"subtract","amount":1}]})
                    {
                        book.act_hand.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"card_played","event_scope":"owner_event","source_relation":"any","event_filter":{"card_type":"随从","cost_changed":true},"operations":[{"kind":"draw","target":"own_leader","amount":1},{"kind":"reduce_countdown","target":"self","amount":1}]})
                    {
                        book.board_reactions.entry(id).or_default().push((
                            "changed_cost_follower".into(),
                            e["operations"].as_array().unwrap().clone(),
                        ));
                        continue;
                    }
                    if section == "listeners"
                        && e["zone"] == "leader_area"
                        && e["source_relation"] == "any"
                        && matches!(
                            e["event"].as_str(),
                            Some("follower_summoned" | "card_played")
                        )
                        && e["event_scope"] == "owner_event"
                    {
                        let mut event = e.clone();
                        let map = event.as_object_mut().unwrap();
                        for key in ["zone", "source_relation", "card_id"] {
                            map.remove(key);
                        }
                        let name = map.remove("event").unwrap();
                        map.insert("trigger".into(), name);
                        crest_listeners.push((id, event));
                        continue;
                    }
                    if section == "listeners"
                        && matches!(e["event"].as_str(), Some("card_played" | "card_fused"))
                        && let Some(ops) = e["operations"].as_array()
                        && *e
                            == json!({"card_id":id,"zone":"board","event":e["event"],"event_scope":"owner_event","source_relation":"any","event_filter":{"tribe_name":"财宝"},"operations":ops})
                    {
                        book.board_reactions.entry(id).or_default().push((
                            "treasure_".to_owned() + e["event"].as_str().unwrap(),
                            ops.clone(),
                        ));
                        continue;
                    }
                    if section == "listeners"
                        && e["event"] == "follower_damaged_survived"
                        && e["event_scope"] == "owner_event"
                        && e["turn_scope"] == "owner_turn"
                        && let Some(ops) = e["operations"].as_array()
                    {
                        let mut shape = json!({"card_id":id,"zone":e["zone"],"event":"follower_damaged_survived","event_scope":"owner_event","turn_scope":"owner_turn","source_relation":e["source_relation"],"operations":ops});
                        let once = e["once_per_turn"] == true;
                        if once {
                            shape["once_per_turn"] = json!(true);
                        }
                        let event = match (e["zone"].as_str(), e["source_relation"].as_str(), once)
                        {
                            (Some("board"), Some("self"), false) => Some("survived"),
                            (Some("board"), Some("self"), true) => Some("survived_once"),
                            (Some("leader_area"), Some("any"), true) => Some("crest_survived"),
                            _ => None,
                        };
                        if shape == *e
                            && let Some(key) = event
                        {
                            book.board_reactions
                                .entry(id)
                                .or_default()
                                .push((key.into(), ops.clone()));
                            continue;
                        }
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"entity_left_play","event_scope":"owner_event","source_relation":"any","event_filter":{"card_type":"随从"},"operations":[{"kind":"change_cost","target":"self","amount":1,"mode":"subtract"}]})
                    {
                        book.leave_discount.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && id == 10634120
                        && e["zone"] == "hand"
                        && e["event"] == "follower_summoned"
                        && e["event_scope"] == "owner_event"
                        && e["event_filter"] == json!({"card_id":10631110})
                        && e["operations"]
                            == json!([{"kind":"change_cost","target":"self","amount":1,"mode":"subtract","duration":"permanent"}])
                    {
                        book.crystal_reduction.insert(id);
                        continue;
                    }
                    if section == "listeners" && e["event"] == "follower_super_evolved" {
                        if book.super_events.insert(id, e.clone()).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"event":"amulet_activated","zone":"hand","event_scope":"owner_event","event_filter":{"tribe_id":21},"operations":[{"kind":"swap_hand_stats","target":"own_leader"},{"kind":"buff_hand_card","target":"self","amount":1,"secondary_amount":0}]})
                    {
                        book.evidence_swap.insert(id);
                        continue;
                    }
                    if section == "listeners" && e["event"] == "spellboosted" {
                        let mut base = json!({"card_id":id,"zone":"hand","event":"spellboosted","event_scope":"owner_event","source_relation":"self","operations":[{"kind":"buff_hand_card","target":"self","amount":1,"secondary_amount":1}]});
                        if *e == base {
                            book.boost_buff.insert(id);
                            continue;
                        }
                        if let (Some(n @ 1..), Some(to)) = (
                            e["conditions"][0]["value"].as_i64(),
                            e["operations"][0]["card_id"].as_i64(),
                        ) {
                            base["conditions"] =
                                json!([{"type":"source_spellboost_count_at_least","value":n}]);
                            base["operations"] =
                                json!([{"kind":"transform","target":"event_source","card_id":to}]);
                            if *e == base {
                                book.boost_transform.insert(id, (n, to));
                                continue;
                            }
                        }
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && (*e
                            == json!({"card_id":id,"zone":"board","event":"card_fused","event_scope":"owner_event","source_relation":"any","operations":ops})
                            || *e
                                == json!({"card_id":id,"zone":"board","event":"card_fused","event_scope":"owner_event","operations":ops}))
                    {
                        book.any_fused_board
                            .entry(id)
                            .or_default()
                            .extend(ops.iter().cloned());
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"card_fused","event_scope":"owner_event","event_filter":{"card_type":"护符"},"operations":ops})
                    {
                        book.amulet_fused_board
                            .entry(id)
                            .or_default()
                            .extend(ops.iter().cloned());
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"card_fused","event_scope":"owner_event","source_relation":"self","operations":ops})
                    {
                        book.fused_events
                            .entry(id)
                            .or_default()
                            .extend(ops.iter().cloned());
                        continue;
                    }
                    if section == "passives"
                        && *e == json!({"card_id":id,"kind":"cannot_be_played"})
                    {
                        book.unplayable.insert(id);
                        continue;
                    }
                    if section == "fusions"
                        && e["material_filter"].is_object()
                        && e.as_object().is_some_and(|m| {
                            m.keys().all(|k| {
                                matches!(
                                    k.as_str(),
                                    "card_id" | "material_filter" | "transform_results"
                                )
                            })
                        })
                    {
                        if book.fusion.insert(id, e.clone()).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"turn_end","event_scope":"owner_event","source_relation":"any","max_activations":3,"operations":ops})
                    {
                        book.end_sequence.insert(id, ops.clone());
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"card_banished","event_scope":"owner_event","turn_scope":"owner_turn","operations":ops})
                    {
                        book.banish_board
                            .entry(id)
                            .or_default()
                            .extend(ops.iter().cloned());
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"card_drawn","event_scope":"owner_event","turn_scope":"owner_turn","operations":ops})
                    {
                        book.draw_board
                            .entry(id)
                            .or_default()
                            .extend(ops.iter().cloned());
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"card_drawn","event_scope":"owner_event","source_relation":"self","operations":[{"kind":"change_cost","target":"self","mode":"set","amount":3,"duration":"until_end_of_turn"}]})
                    {
                        book.draw_three.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && matches!(id, 10731310 | 10733310)
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"earth_rite_activated","event_scope":"owner_event","operations":[{"kind":"change_cost","target":"self","mode":"add","amount":-1,"duration":"until_end_of_turn"}]})
                    {
                        book.rite_discount.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"card_played","event_scope":"owner_event","source_relation":"other","operations":[{"kind":"change_cost","target":"self","amount":1,"mode":"subtract","duration":"until_end_of_turn"}]})
                    {
                        book.play_discount.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"follower_summoned","event_scope":"owner_event","event_filter":{"card_type":"随从","cost_min":5},"operations":[{"kind":"change_cost","target":"self","amount":1,"mode":"subtract","duration":"until_end_of_turn"}]})
                    {
                        book.summon_discount.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"follower_summoned","event_scope":"owner_event","source_relation":"self","operations":[{"kind":"add_attack_restriction","target":"self","restriction":"cannot_attack","duration":"permanent"}]})
                    {
                        book.no_attack.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && e["zone"] == "board"
                        && e["event"] == "turn_ended"
                        && e["turn_scope"] == "owner_turn"
                        && e.as_object().is_some_and(|m| {
                            m.keys().all(|k| {
                                matches!(
                                    k.as_str(),
                                    "card_id"
                                        | "event"
                                        | "zone"
                                        | "turn_scope"
                                        | "operations"
                                        | "notes"
                                        | "implemented_text"
                                        | "coverage"
                                )
                            })
                        })
                    {
                        book.own_end
                            .entry(id)
                            .or_default()
                            .extend(ops.iter().cloned());
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"turn_ended","event_scope":"owner_event","operations":[{"kind":"change_cost","target":"self","amount":1,"mode":"subtract","conditions":[{"type":"controller_combo_at_least","value":3}]}]})
                    {
                        book.combo_discount.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && *e
                            == json!({"card_id":id,"event":"leader_healed","zone":"board","event_scope":"owner_event","source_relation":"any","turn_scope":"owner_turn","operations":ops})
                    {
                        book.heal_board
                            .entry(id)
                            .or_default()
                            .extend(ops.iter().cloned());
                        continue;
                    }
                    if section == "listeners"
                        && e["event"] == "card_played"
                        && e["zone"] == "board"
                        && e["event_scope"] == "owner_event"
                        && e["event_filter"] == json!({"card_type":"法术"})
                        && e.as_object().is_some_and(|m| {
                            m.keys().all(|k| {
                                matches!(
                                    k.as_str(),
                                    "card_id"
                                        | "event"
                                        | "zone"
                                        | "event_scope"
                                        | "source_relation"
                                        | "event_filter"
                                        | "operations"
                                        | "turn_scope"
                                        | "once_per_turn"
                                        | "conditions"
                                )
                            })
                        })
                        && e["operations"].as_array().is_some_and(|ops| {
                            ops.iter().all(|op| {
                                matches!(
                                    op["kind"].as_str(),
                                    Some(
                                        "damage_unit" | "damage_leader" | "summon" | "evolve_unit"
                                    )
                                )
                            })
                        })
                        && (e.get("conditions").is_none()
                            || e["conditions"] == json!([{"type":"source_evolved"}]))
                        && e.get("source_relation").is_none_or(|v| v == "other")
                        && e.get("turn_scope").is_none_or(|v| v == "owner_turn")
                    {
                        if book.spell_board.insert(id, e.clone()).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"event":"amulet_activated","zone":"hand","event_scope":"owner_event","operations":[{"kind":"change_cost","target":"self","amount":1,"mode":"subtract"}]})
                    {
                        book.act_hand.insert(id);
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && (*e
                            == json!({"card_id":id,"event":"amulet_activated","zone":"board","event_scope":"owner_event","operations":ops})
                            || (e["source_relation"] == "other"
                                && e["event"] == "amulet_activated"
                                && e["zone"] == "board"
                                && e["event_scope"] == "owner_event"
                                && e.as_object().is_some_and(|m| {
                                    m.keys().all(|k| {
                                        matches!(
                                            k.as_str(),
                                            "card_id"
                                                | "event"
                                                | "zone"
                                                | "event_scope"
                                                | "operations"
                                                | "source_relation"
                                                | "notes"
                                                | "implemented_text"
                                                | "coverage"
                                        )
                                    })
                                })))
                    {
                        book.act_board
                            .entry(id)
                            .or_default()
                            .extend(ops.iter().cloned());
                        continue;
                    }
                    if section == "listeners"
                        && let Some(value @ 0..=40) =
                            e["operations"][0]["conditions"][0]["value"].as_i64()
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"turn_ended","event_scope":"owner_event","operations":[{"kind":"change_cost","target":"self","amount":1,"mode":"subtract","conditions":[{"type":"controller_health_at_most","value":value}]}]})
                    {
                        book.end_health_discount.insert(id, value as i32);
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                    {
                        if let Some(conditions) = e.get("conditions")
                            && *e
                                == json!({"card_id":id,"zone":"board","event":"turn_ended","event_scope":"owner_event","turn_scope":"owner_turn","conditions":conditions,"operations":ops})
                            && conditions
                                == &json!([{"type":"controller_board_has","value":3,"card_type_filter":"护符"}])
                        {
                            book.board_reactions.entry(id).or_default().push(("turn_ended".into(),vec![json!({"kind":"conditional","target":"own_leader","conditions":conditions,"then":ops})]));
                            continue;
                        }
                        if let Some(dead) = e["event_filter"]["card_id"].as_i64()
                            && *e
                                == json!({"card_id":id,"zone":"board","event":"follower_destroyed","event_scope":"any_event","turn_scope":"any_turn","source_relation":"any","event_filter":{"card_type":"随从","card_id":dead},"operations":ops})
                        {
                            book.board_reactions
                                .entry(id)
                                .or_default()
                                .push((format!("destroyed:{dead}"), ops.clone()));
                            continue;
                        }
                        if *e
                            == json!({"card_id":id,"zone":"board","event":"card_played","event_scope":"owner_event","source_relation":"other","operations":[{"kind":"conditional","target":"own_leader","conditions":[{"type":"board_has_other_card_with_event_source_base_cost"}],"then":[{"kind":"reduce_countdown","target":"self","amount":1}]}]})
                        {
                            book.board_reactions
                                .entry(id)
                                .or_default()
                                .push(("matching_cost".into(), vec![ops[0]["then"][0].clone()]));
                            continue;
                        }
                        let event = if *e
                            == json!({"card_id":id,"zone":"board","event":"follower_evolved","event_scope":"owner_event","source_relation":"any","operations":ops})
                        {
                            Some("ally_evolved")
                        } else if *e
                            == json!({"card_id":id,"zone":"board","event":"follower_stats_increased","event_scope":"owner_event","turn_scope":"owner_turn","source_relation":"self","once_per_turn":true,"operations":ops})
                        {
                            Some("first_buff")
                        } else if *e
                            == json!({"card_id":id,"zone":"board","event":"follower_stats_increased","event_scope":"owner_event","source_relation":"self","operations":ops})
                        {
                            Some("buffed")
                        } else {
                            None
                        };
                        if let Some(key) = event {
                            book.board_reactions
                                .entry(id)
                                .or_default()
                                .push((key.into(), ops.clone()));
                            continue;
                        }
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"event":"follower_summoned","zone":"board","event_scope":"owner_event","operations":[{"kind":"damage_unit","target":"random_enemy_unit","amount":3}],"event_filter":{"tribe_name":"巨像"}})
                    {
                        let mut listener = e.clone();
                        listener["event_filter"]["card_type"] = json!("随从");
                        listener["source_relation"] = json!("any");
                        if book.on_other.insert(id, listener).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && e["event"] == "follower_summoned"
                        && e["zone"] == "board"
                        && matches!(
                            e["event_scope"].as_str(),
                            Some("opponent_event" | "owner_event")
                        )
                        && matches!(e["source_relation"].as_str(), Some("other" | "any"))
                        && (e.get("turn_scope").is_none() || e["turn_scope"] == "owner_turn")
                        && e["event_filter"]["card_type"] == "随从"
                        && e.as_object().is_some_and(|m| {
                            m.keys().all(|k| {
                                matches!(
                                    k.as_str(),
                                    "card_id"
                                        | "event"
                                        | "zone"
                                        | "event_scope"
                                        | "source_relation"
                                        | "turn_scope"
                                        | "event_filter"
                                        | "operations"
                                        | "coverage"
                                        | "implemented_text"
                                        | "notes"
                                )
                            })
                        })
                    {
                        if book.on_other.insert(id, e.clone()).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && let Some(ops) = e["operations"].as_array()
                        && !ops.is_empty()
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"follower_summoned","event_scope":"owner_event","source_relation":"self","operations":ops})
                        && ops.iter().all(|op| {
                            matches!(
                                op["kind"].as_str(),
                                Some(
                                    "draw"
                                        | "heal_leader"
                                        | "buff_unit"
                                        | "conditional"
                                        | "banish_lowest_cost_hand"
                                        | "evolve_unit"
                                        | "summon_exact_copy"
                                )
                            )
                        })
                    {
                        book.on_entry
                            .entry(id)
                            .or_default()
                            .extend(ops.iter().cloned());
                        continue;
                    }
                    if section == "activations"
                        && let Some(cost @ 0..=10) = e["cost"].as_u64()
                        && *e == json!({"card_id":id,"cost":cost})
                    {
                        if book.activation_cost.insert(id, cost as u8).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && let Some(amount) = e["operations"][0]["amount"]
                            .as_i64()
                            .filter(|n| *n > 0 && *n <= 40)
                        && *e
                            == json!({"card_id":id,"zone":"hand","event":"follower_evolved","event_scope":"owner_event","operations":[{"kind":"change_cost","target":"self","amount":amount,"mode":"subtract"}]})
                    {
                        if book.reductions.insert(id, amount).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && let Some(n @ 1..=40) = e["operations"][0]["amount"].as_u64()
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"card_played","event_scope":"owner_event","source_relation":"other","event_filter":{"card_type":"法术"},"operations":[{"kind":"reduce_countdown","target":"self","amount":n}]})
                    {
                        if book.spell_countdown.insert(id, n as u8).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "listeners"
                        && *e
                            == json!({"card_id":id,"zone":"board","event":"turn_ended","event_scope":"opponent_event","operations":[{"kind":"destroy","target":"self"}]})
                    {
                        book.opponent_end_destroy.insert(id);
                        continue;
                    }
                    if section == "passives"
                        && *e == json!({"card_id":id,"kind":"cannot_be_destroyed_by_effects"})
                    {
                        book.destroy_immune.insert(id);
                        continue;
                    }
                    if section == "passives"
                        && let (Some(threshold @ 1..=40), Some(n @ 0..=40)) =
                            (e["threshold"].as_i64(), e["amount"].as_i64())
                        && *e
                            == json!({"card_id":id,"kind":"incoming_damage_replacement","amount":n,"threshold":threshold})
                    {
                        if book.damage_replace.insert(id, (threshold, n)).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "passives" && *e == json!({"card_id":id,"kind":"ignores_ward"}) {
                        book.ignores_ward.insert(id);
                        continue;
                    }
                    if section == "passives"
                        && let Some(n @ 2..=3) = e["amount"].as_u64()
                        && *e == json!({"card_id":id,"kind":"attacks_per_turn","amount":n})
                    {
                        if book.attack_limits.insert(id, n as u8).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "passives"
                        && e["kind"] == "forces_enemy_ability_target"
                        && e.as_object().is_some_and(|m| {
                            m.keys()
                                .all(|k| matches!(k.as_str(), "card_id" | "kind" | "notes"))
                        })
                    {
                        book.forced_target.insert(id);
                        continue;
                    }
                    if section == "passives"
                        && e["kind"] == "non_intrinsic_keyword"
                        && let Some(keyword) = e["keyword"].as_str()
                        && e.as_object().is_some_and(|obj| {
                            obj.keys().all(|key| {
                                matches!(key.as_str(), "kind" | "card_id" | "keyword" | "notes")
                            })
                        })
                    {
                        if !book
                            .non_intrinsic
                            .entry(id)
                            .or_default()
                            .insert(keyword.into())
                        {
                            return Err(
                                format!("duplicate keyword exclusion {id} {keyword}").into()
                            );
                        }
                        continue;
                    }
                    if section == "passives"
                        && let Some(n @ 1..=40) = e["amount"].as_i64()
                        && *e == json!({"card_id":id,"kind":"spellboost_cost_reduction","amount":n})
                    {
                        if book.boost_reductions.insert(id, n).is_some() {
                            book.other.insert(id);
                        }
                        continue;
                    }
                    if section == "passives" && *e == json!({"card_id":id,"kind":"banish_on_leave"})
                    {
                        book.banish_on_leave.insert(id);
                        continue;
                    }
                    if section == "intrinsic_keywords" {
                        book.intrinsic
                            .insert(id, serde_json::from_value(e["keywords"].clone())?);
                        continue;
                    }
                    if section == "vanilla_cards" {
                        book.vanilla.insert(id);
                        continue;
                    }
                    if section != "rules" {
                        book.other.insert(id);
                        continue;
                    }
                    let trigger = e["trigger"].as_str().ok_or("missing trigger")?.to_owned();
                    if book
                        .triggers
                        .insert((id, trigger.clone()), e.clone())
                        .is_some()
                    {
                        return Err(format!("duplicate trigger {trigger} for card {id}").into());
                    }
                }
            }
        }
        for (id, event) in crest_listeners {
            if let Some([def]) = book.emblems.get_mut(&id).map(Vec::as_mut_slice)
                && let Some(events) = def["triggers"].as_array_mut()
            {
                events.push(event);
            } else {
                book.other.insert(id);
            }
        }
        Ok(book)
    }
    pub fn draw_spells(&self, repo: &Repository) -> BTreeMap<i64, usize> {
        self.compile(repo)
            .into_iter()
            .filter_map(|(id, program)| {
                let card = repo.get(id)?;
                if !card.initial_eligible()
                    || card.card_type != "法术"
                    || program.triggers.len() != 1
                {
                    return None;
                }
                let [op] = program.triggers.get("play")?.as_slice() else {
                    return None;
                };
                (op.kind == "draw"
                    && op.target == "own_leader"
                    && op.expression.is_none()
                    && op.conditions.is_empty()
                    && !op.requires_target)
                    .then_some((id, op.amount as usize))
            })
            .collect()
    }
    pub fn report(&self, repo: &Repository) -> Value {
        json!({"compiled":self.compile(repo).keys().copied().collect::<Vec<_>>(),"enabled":self.eligible(repo),"files":self.files,"entries":self.sections,"draw_spells":self.draw_spells(repo),"basic_followers":repo.training_pool(None,None).iter().map(|c|c.card_id).collect::<Vec<_>>()})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflicting_and_partial_rules() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let entry = json!({"card_id":10031310,"trigger":"play","operations":[{"kind":"draw","target":"own_leader","amount":1}]});
        let write = |v: Value| fs::write(dir.path().join("test.json"), v.to_string()).unwrap();
        write(json!([entry, entry]));
        assert!(RuleBook::load(dir.path()).is_err());
        write(json!({"rules":[entry],"listeners":[{"card_id":10031310}]}));
        assert!(RuleBook::load(dir.path()).is_err());
        // A structurally valid but unsupported listener must still exclude the card.
        write(json!({"rules":[entry],"listeners":[{
            "card_id":10031310,"event":"amulet_activated","zone":"board",
            "operations":[{"kind":"draw","target":"own_leader","amount":5}]
        }]}));
        assert!(
            RuleBook::load(dir.path())
                .unwrap()
                .draw_spells(&repo)
                .is_empty()
        );
    }
}
