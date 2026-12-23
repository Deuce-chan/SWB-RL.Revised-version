// Four L plans modes against the visible position before sampling the source.
impl Battle<'_> {
    fn encode_modes_l(&self, row: &mut [f32]) {
        use sha2::{Digest, Sha256};
        if self.mode_options.is_empty() {
            return;
        }
        let Some(effects::Job::Effect { op, .. }) = self.queue.jobs.front() else {
            return;
        };
        for (j, (id, &index)) in self
            .mode_options
            .iter()
            .zip(&self.queue.options)
            .take(16)
            .enumerate()
        {
            let Some(label) = op.mode_labels.get(index as usize) else {
                continue;
            };
            let hash = Sha256::digest(serde_json::to_vec(&("mode", id, label)).unwrap());
            let off = 13853 + j * 5;
            row[off] = 1.;
            for k in 0..4 {
                row[off + 1 + k] = hash[k] as f32
            }
        }
    }

    // The pending effect must originate from the chosen entity. Never bind a
    // coincidentally named mode belonging to a listener or a later card.
    fn pending_l(&self, plan: (u64, &str)) -> Option<usize> {
        let effects::Job::Effect { source, .. } = self.queue.jobs.front()? else {
            return None;
        };
        if *source != plan.0 {
            return None;
        }
        self.mode_options
            .iter()
            .position(|s| s.strip_prefix("choose_one:") == Some(plan.1))
            .map(|k| 45 + k)
    }
    pub fn commit_l(&self, plan: Option<(u64, &str)>, mask: &mut [u8; 112]) {
        if let Some(k) = plan.and_then(|p| self.pending_l(p))
            && mask[k] != 0
        {
            mask.fill(0);
            mask[k] = 1;
        }
    }
    pub fn menus_l(
        &self,
        mask: &[u8; 112],
        hint: &mut [f32; 1034],
    ) -> [Option<(u64, &'static str)>; 112] {
        let mut menus = [None; 112];
        if self.state.phase != Phase::Main {
            return menus;
        }
        for action in self.legal() {
            let k = self.slot(action);
            if mask[k] != 0
                && let Some((source, mode, value)) = self.menu_l(action)
            {
                hint[26 + 9 * k] += value as f32;
                if !mode.is_empty() {
                    menus[k] = Some((source, mode));
                }
            }
        }
        menus
    }
    fn menu_l(&self, a: Action) -> Option<(u64, &'static str, f64)> {
        let i = self.active();
        let j = 1 - i;
        let p = &self.state.players[i];
        let q = &self.state.players[j];
        let (cid, source, evo, paid) = match a {
            Action::PlayCard(k) => {
                let (id, e) = p.hand[k];
                (id, e, false, self.cost(id, e))
            }
            Action::Evolve(e) | Action::SuperEvolve(e) => {
                let id = self.boards[i].iter().find(|u| u.entity_id == e)?.card_id;
                if !matches!(id, 10514120 | 10733110 | 10854110 | 10944120) {
                    return None;
                }
                (id, e, true, 0)
            }
            _ => return None,
        };
        let mine = || self.boards[i].iter().filter(|u| !u.amulet);
        let foes = || self.boards[j].iter().filter(|u| !u.amulet);
        let clear = |d: i64, defense: bool| {
            foes()
                .filter(|u| defense || !u.barrier)
                .map(|u| {
                    if u.health <= d {
                        0.42 * u.attack as f64 + 0.45
                    } else {
                        0.08 * d as f64
                    }
                })
                .sum::<f64>()
        };
        let aoe = |d| clear(d, false);
        let hit = |d| aoe(d) / foes().count().max(1) as f64;
        let face = |d: i32| {
            if q.health <= d && self.leader_barriers[j] == 0 && !self.leader_protected[j] {
                12.
            } else {
                0.53 * d as f64
            }
        };
        let heal = |d: i32| 0.5 * (p.max_health - p.health).clamp(0, d) as f64;
        let earth = self.boards[i]
            .iter()
            .map(|u| u.earth_sigil_count)
            .sum::<u32>();
        let free = (9 + usize::from(!evo)).saturating_sub(p.hand.len()).min(2);
        let draw = 0.63 * free.min(p.deck.len().saturating_sub(1)) as f64;
        let mana = 0.53 * (p.max_mana as i64 - p.mana as i64 + paid).clamp(0, 2) as f64;
        let options: &[(&'static str, f64)] = match cid {
            10732310 => &[
                (
                    "earth_sigils",
                    0.85 + if p.hand.iter().any(|h| h.0 == 11034120) {
                        0.55
                    } else {
                        0.
                    },
                ),
                (
                    "earth_rite_damage",
                    if earth >= 2 { aoe(2) - 0.35 } else { -2. },
                ),
            ],
            10733110 if earth > 0 => &[("damage_all", aoe(3)), ("draw_two", draw)],
            10514120 => &[
                ("add_fairies", 0.42 * free as f64),
                ("restore_mana", mana),
                ("distribute_damage", hit(3)),
            ],
            10803310 => &[
                ("damage", hit(3)),
                (
                    "reanimate",
                    if self.boards[i].len() < 5 && p.shadows > 0 {
                        0.94
                    } else {
                        0.
                    },
                ),
                (
                    "buff",
                    0.65 * mine()
                        .filter(|u| {
                            u.ready && !u.used && u.face && !u.cannot_attack.contains(&true)
                        })
                        .count() as f64
                        + 0.2 * mine().count() as f64,
                ),
            ],
            10804110 => &[
                (
                    "banish_followers",
                    aoe(99) - mine().map(|u| 0.4 * u.attack as f64 + 0.45).sum::<f64>(),
                ),
                (
                    "banish_amulets",
                    0.7 * ((self.boards[j].len() - foes().count()) as f64
                        - (self.boards[i].len() - mine().count()) as f64),
                ),
                (
                    "banish_emblems",
                    0.7 * (self.emblems[j].len() as f64 - self.emblems[i].len() as f64),
                ),
            ],
            10823310 if self.boards[i].len() >= 2 => return Some((source, "", hit(4) + heal(2))),
            10823310 => &[("damage", hit(4)), ("heal", heal(2))],
            10854110 if evo => &[("draw_two", draw), ("restore_two_mana", mana)],
            10854110 => &[
                ("leader_swing", face(4) + heal(4)),
                ("board_and_ep", aoe(5) + 0.35),
            ],
            10864120 => &[
                ("damage_followers", aoe(3)),
                ("damage_leader", face(3)),
                ("heal_leader", heal(3)),
            ],
            10944120 => &[("first", heal(3) + draw / 2.), ("second", clear(4, true))],
            10954120 => &[
                (
                    "first",
                    if p.health <= 2 {
                        -10.
                    } else if foes().any(|u| u.ward) {
                        0.4
                    } else {
                        face(8)
                    },
                ),
                ("second", aoe(8) + 0.8),
            ],
            11063310 => &[
                ("mode1", hit(4) + 0.45),
                ("mode2", if p.hand.len() > 1 { 1.15 } else { 0.7 }),
            ],
            _ => return None,
        };
        let &(mode, score) = options.iter().rev().max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((source, mode, score))
    }
}
impl Battle<'_> {
    fn mode_step_l(&mut self, slot: usize) -> bool {
        let plan = if self.state.phase == Phase::Main {
            self.legal()
                .into_iter()
                .find(|a| self.slot(*a) == slot)
                .and_then(|a| self.menu_l(a))
        } else {
            None
        };
        if self.step(slot).is_err() {
            return false;
        }
        if let Some((e, mode, _)) = plan
            && let Some(k) = self.pending_l((e, mode))
        {
            return self.step(k).is_ok();
        }
        true
    }
}
#[test]
fn snack_mode_commit_and_label() {
    use sha2::{Digest, Sha256};
    let repo = Repository::open("../data/cards.sqlite3").unwrap();
    let rules = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
    let cards = repo
        .training_pool(Some(3), None)
        .iter()
        .cycle()
        .take(40)
        .map(|c| c.card_id)
        .collect::<Vec<_>>();
    let mut b =
        Battle::with_rules(&repo, 17, [3, 3], [cards.clone(), cards], false, &rules).unwrap();
    let i = b.active();
    b.state.players[i].mana = 5;
    b.state.players[i].hand = vec![(10732310, 800)];
    let (e, mode, _) = b.menu_l(Action::PlayCard(0)).unwrap();
    assert_eq!(mode, "earth_sigils");
    b.apply(i, Action::PlayCard(0)).unwrap();
    assert_eq!(b.pending_l((e, mode)), Some(45));
    assert_eq!(b.pending_l((e + 1, mode)), None);
    let mut row = vec![0.; 17047];
    b.encode_modes_l(&mut row);
    let hash = Sha256::digest(r#"["mode","choose_one:earth_sigils","土之印+4"]"#.as_bytes());
    assert_eq!(row[13853], 1.);
    for k in 0..4 {
        assert_eq!(row[13854 + k], hash[k] as f32);
    }
    let mut mask = b.checked_mask().unwrap();
    b.commit_l(Some((e, mode)), &mut mask);
    assert_eq!(mask.iter().sum::<u8>(), 1);
    assert_eq!(mask[45], 1);
}
