//! Acting seat's extra V1 input. Indices refer to the model vocabulary; zero is padding.
//! The first 35 values are own hand (9), own and enemy board (5 each), then
//! the visible options (16). Each option also has four numeric features.
//! Entity IDs are used only to join an option to a visible zone.
use super::{Battle, Phase, effects::Job};
use std::collections::BTreeMap;

const OPTIONS: usize = 19;
const DETAILS: usize = OPTIONS + 16;

impl Battle<'_> {
    pub fn v1_identity(&self, vocab: &BTreeMap<i64, u16>) -> [f32; 99] {
        let mut row = [0.; 99];
        let i = self.active();
        let p = &self.state.players[i];
        let token = |card: &i64| f32::from(vocab.get(card).copied().unwrap_or_default());
        for (slot, (id, _)) in row[..9].iter_mut().zip(&p.hand) {
            *slot = token(id);
        }
        for (side, board) in [&self.boards[i], &self.boards[1 - i]]
            .into_iter()
            .enumerate()
        {
            let start = 9 + 5 * side;
            for (slot, unit) in row[start..start + 5].iter_mut().zip(board) {
                *slot = token(&unit.card_id);
            }
        }

        if self.mulligan_pending() {
            // Each mulligan action is a subset of the first four visible hand slots.
            for (mask, flags) in row[DETAILS..].as_chunks_mut::<4>().0.iter_mut().enumerate() {
                for (pos, value) in flags.iter_mut().enumerate() {
                    *value = ((mask >> pos) & 1) as f32;
                }
            }
        } else if self.state.phase == Phase::AwaitingChoice {
            let page = self.queue.grave_page.unwrap_or(0);
            for (slot, &option) in self
                .queue
                .options
                .iter()
                .skip(page * 16)
                .take(16)
                .enumerate()
            {
                let (card, features) = self.v1_option(slot, option);
                row[OPTIONS + slot] = card.map_or(0., |id| token(&id));
                let start = DETAILS + 4 * slot;
                row[start..start + 4].copy_from_slice(&features);
            }
        }
        row
    }

    fn v1_option(&self, slot: usize, option: u64) -> (Option<i64>, [f32; 4]) {
        let i = self.active();
        let p = &self.state.players[i];
        // A mode's option is its original ordinal, including after earlier picks.
        // Handle it before entity matching, even when the two numbers coincide.
        if let Some(label) = self.mode_options.get(slot) {
            use sha2::{Digest, Sha256};
            let source_card = match self.queue.jobs.front() {
                Some(Job::Effect { source, .. }) => self
                    .boards
                    .iter()
                    .flatten()
                    .find(|u| u.entity_id == *source)
                    .map(|u| u.card_id)
                    .or_else(|| {
                        self.queue.jobs.iter().find_map(|job| match job {
                            Job::Grave(owner, id, e) if *owner == i && e == source => Some(*id),
                            _ => None,
                        })
                    }),
                _ => None,
            };
            // A stable public label distinguishes unrelated modes at the same ordinal.
            let hash = Sha256::digest(label.as_bytes());
            let part = |a, b| f32::from(u16::from_le_bytes([hash[a], hash[b]])) / 65535.;
            return (
                source_card,
                [0.5, (option + 1) as f32 / 16., part(0, 1), part(2, 3)],
            );
        }
        if let Some(page) = self.queue.grave_page {
            let card = p.graveyard.iter().find(|c| c.1 == option).map(|c| c.0);
            let pages = self.queue.options.len().div_ceil(16);
            return (
                card,
                [
                    0.625,
                    (slot + 1) as f32 / 16.,
                    page as f32 / pages.max(1) as f32,
                    pages as f32 / 16.,
                ],
            );
        }
        if option == u64::MAX || option == u64::MAX - 1 {
            let enemy = option == u64::MAX;
            let leader = &self.state.players[if enemy { 1 - i } else { i }];
            return (
                None,
                [
                    if enemy { -0.25 } else { 0.25 },
                    0.,
                    leader.health as f32 / 20.,
                    leader.max_health as f32 / 20.,
                ],
            );
        }
        // The sign identifies the board side. The position indexes the 304-value
        // observation, so two identical cards with different states remain distinct.
        for (side, owner) in [(0.125, i), (-0.125, 1 - i)] {
            if let Some((pos, u)) = self.boards[owner]
                .iter()
                .enumerate()
                .find(|(_, u)| u.entity_id == option)
            {
                return (
                    Some(u.card_id),
                    [
                        side,
                        (pos + 1) as f32 / 5.,
                        u.attack as f32 / 10.,
                        u.health as f32 / 10.,
                    ],
                );
            }
        }
        let fusion = self
            .fusion_target
            .and_then(|dest| p.hand.iter().position(|c| c.1 == dest));
        let dest = fusion.map_or(0., |pos| (pos + 1) as f32 / 9.);
        if let Some(pos) = fusion
            && option == 0
        {
            // Before selecting material there is only cancel. Confirm is inserted
            // immediately before cancel when at least one material has been chosen.
            let confirm = slot + 1 < self.queue.options.len();
            return (
                Some(p.hand[pos].0),
                [if confirm { 0.875 } else { 1. }, dest, 0., 0.],
            );
        }
        if let Some((pos, &(card, e))) = p.hand.iter().enumerate().find(|(_, c)| c.1 == option) {
            return (
                Some(card),
                [
                    if fusion.is_some() { 0.75 } else { 0.375 },
                    (pos + 1) as f32 / 9.,
                    self.cost(card, e) as f32 / 10.,
                    dest,
                ],
            );
        }
        // An unresolved choice conveys no hidden identity.
        (None, [0.; 4])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Repository;
    use crate::opening::battle::Action;
    use crate::rulebook::{RuleBook, compiler::Op};
    use serde_json::json;

    fn fixture(repo: &Repository, mulligan: bool) -> (Battle<'_>, BTreeMap<i64, u16>) {
        let ids: Vec<_> = repo
            .training_pool(Some(2), None)
            .iter()
            .cycle()
            .take(40)
            .map(|c| c.card_id)
            .collect();
        let rules = RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
        let game =
            Battle::with_rules(repo, 17, [2, 2], [ids.clone(), ids], mulligan, &rules).unwrap();
        let vocab = repo.card_ids().zip(1..=u16::MAX).collect();
        (game, vocab)
    }

    #[test]
    fn all_eligible_cards_have_distinct_tokens_even_when_features_match() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let (mut g, v) = fixture(&repo, false);
        let i = g.active();
        g.state.players[i].hand = vec![(10021310, 900)];
        let old = g.observation(i).unwrap();
        let first = g.v1_identity(&v);
        g.state.players[i].hand[0].0 = 10031320;
        assert_eq!(old, g.observation(i).unwrap());
        assert_ne!(first, g.v1_identity(&v));
        let mut seen = std::collections::BTreeSet::new();
        for id in g
            .programs
            .keys()
            .filter(|id| repo.get(**id).unwrap().initial_eligible())
        {
            g.state.players[i].hand[0].0 = *id;
            let token = g.v1_identity(&v)[0] as u16;
            assert!(token > 0 && seen.insert(token));
        }
        assert!(!seen.is_empty());
    }

    #[test]
    fn no_hidden_cards_deck_order_or_entity_numbers() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let (mut g, v) = fixture(&repo, true);
        let i = g.active();
        let before = g.v1_identity(&v);
        assert_eq!(&before[DETAILS + 20..DETAILS + 24], &[1., 0., 1., 0.]);
        g.state.players[1 - i].hand[0].0 = 10031320;
        g.state.players[1 - i].deck.reverse();
        g.state.players[i].deck.reverse();
        g.state.players[i].hand[0].1 += 1000;
        assert_eq!(before, g.v1_identity(&v));
        g.state.phase = Phase::AwaitingChoice;
        g.queue.options = vec![g.state.players[1 - i].hand[0].1];
        let hidden = g.v1_identity(&v);
        assert!(hidden[OPTIONS..].iter().all(|&x| x == 0.));
        g.state.players[1 - i].hand[0].0 = 10021310;
        assert_eq!(hidden, g.v1_identity(&v));
    }

    #[test]
    fn target_order_and_board_slots_share_the_legal_choice_order() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let (mut g, v) = fixture(&repo, false);
        let i = g.active();
        g.summon(i, 90021110).unwrap();
        g.summon(1 - i, 90021120).unwrap();
        g.summon(1 - i, 90021110).unwrap();
        g.queue(i, 10443310, 711, "play");
        g.resolve(None).unwrap();
        let row = g.v1_identity(&v);
        assert_eq!(row[9], f32::from(v[&90021110]));
        assert_eq!(
            &row[14..16],
            &[f32::from(v[&90021120]), f32::from(v[&90021110])]
        );
        assert_eq!(&row[OPTIONS..OPTIONS + 2], &row[14..16]);
        let mask = g.checked_mask().unwrap();
        g.queue.options.reverse();
        let reversed = g.v1_identity(&v);
        assert_eq!(mask, g.checked_mask().unwrap());
        assert_eq!(row[OPTIONS], reversed[OPTIONS + 1]);
        assert_eq!(
            &row[DETAILS..DETAILS + 4],
            &reversed[DETAILS + 4..DETAILS + 8]
        );
        assert_ne!(row, reversed);
        g.step(45).unwrap();
        assert_eq!(g.banished[1 - i][0].0, 90021110);
    }

    #[test]
    fn graveyard_pages_and_fusion_controls() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let (mut g, v) = fixture(&repo, false);
        let i = g.active();
        g.state.players[i].graveyard = (0..17)
            .map(|k| (if k == 16 { 11054120 } else { 10702110 }, 800 + k))
            .collect();
        let op = Op::parse(
            &json!({"kind":"return_from_graveyard_to_hand","target":"own_graveyard_card"}),
        )
        .unwrap();
        g.queue.jobs.push_back(Job::Effect {
            owner: i,
            source: 999,
            op: Box::new(op),
        });
        g.resolve(None).unwrap();
        assert_eq!(g.v1_identity(&v)[OPTIONS], f32::from(v[&10702110]));
        g.step(62).unwrap();
        let page = g.v1_identity(&v);
        assert_eq!(page[OPTIONS], f32::from(v[&11054120]));
        assert!(page[OPTIONS + 1..DETAILS].iter().all(|&x| x == 0.));
        g.step(63).unwrap();
        g.state.players[i].hand = vec![(10934110, 900), (10702110, 901), (10702110, 902)];
        g.apply(i, Action::BeginFusion(900)).unwrap();
        let fusion = g.v1_identity(&v);
        assert_eq!(fusion[OPTIONS], fusion[1]);
        assert_eq!(fusion[DETAILS + 8], 1.);
        g.apply(i, Action::Choose(0)).unwrap();
        let fusion = g.v1_identity(&v);
        assert_eq!(fusion[DETAILS + 4], 0.875);
        assert_eq!(fusion[DETAILS + 8], 1.);
        assert_ne!(fusion[DETAILS + 1], 2. / 9.);
    }

    #[test]
    fn mode_identity_survives_the_removal_of_an_earlier_option() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let (mut g, v) = fixture(&repo, false);
        let i = g.active();
        let op=Op::parse(&json!({"kind":"choose_one","choose_count":2,"options":[
            {"id":"earn","operations":[{"kind":"add_shadows","target":"own_leader","amount":4}]},
            {"id":"strike","operations":[{"kind":"damage_leader","target":"enemy_leader","amount":3}]}
        ]})).unwrap();
        g.queue.jobs.push_back(Job::Effect {
            owner: i,
            source: 999,
            op: Box::new(op),
        });
        g.queue.jobs.push_back(Job::Grave(i, 10021310, 999));
        g.resolve(None).unwrap();
        let before = g.v1_identity(&v);
        assert_eq!(before[OPTIONS], f32::from(v[&10021310]));
        assert_ne!(
            &before[DETAILS + 2..DETAILS + 4],
            &before[DETAILS + 6..DETAILS + 8]
        );
        g.apply(i, Action::Choose(0)).unwrap();
        let after = g.v1_identity(&v);
        assert_eq!(
            &after[DETAILS..DETAILS + 4],
            &before[DETAILS + 4..DETAILS + 8]
        );
        assert_eq!(after[OPTIONS + 1], 0.);
    }
}
