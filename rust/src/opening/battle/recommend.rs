//! Public tactical projection for supported matches. No hidden deck order or rival hand identities.
use super::*;

impl Battle<'_> {
    fn public_board(&self, i: usize) -> Vec<Value> {
        self.boards[i]
            .iter().filter(|u|!u.amulet)
            .map(|u| {
                json!({
                "key":u.entity_id,"card":u.card_id,"attack":u.attack,"hp":u.health,
                "guard":u.ward,"hidden":u.ambush||u.intimidate,"shield":u.barrier,"bane":u.bane,"drain":u.drain,"evolved":u.evolved,"ready":u.ready&&!u.used&&u.face&&!u.cannot_attack.contains(&true),
                "protected":u.super_evolved&&self.active()==i
                })
            })
            .collect()
    }
    pub fn recommend(&self, view: &Value, prior: &Value) -> Result<Value, String> {
        crate::tactics::advice(self.public_request(view,prior)?,self.active(),self.state.turn)
    }
    pub(super) fn public_request(&self, view:&Value, prior:&Value)->Result<Value,String>{
        if self.state.phase != Phase::Main {
            return Err("tactical evaluation requires the main phase".into());
        }
        let i = self.active();
        let j = 1 - i;
        let p = &self.state.players[i];
        let foe = &self.state.players[j];
        let t = foe.turns_started + 1;
        let first = u8::from(j == self.state.first_player);
        let extra = foe.extra_pp_available || (first == 0 && t == 6 && foe.extra_pp_uses == 1);
        let evo = if foe.super_evolution_points > 0 && t >= 6 + first {
            3
        } else if foe.evolution_points > 0 && t >= 4 + first {
            2
        } else {
            0
        };
        let pos = json!({"mine":self.public_board(i),"foes":self.public_board(j),"hp":p.health,"enemy_hp":foe.health,
"slots":5-self.boards[j].len(),"pp":(foe.max_mana+1).min(10)+u8::from(extra),"evo":evo,"shadows":foe.shadows,
"hand":p.hand.len(),"their_hand":foe.hand.len(),"mana":p.mana});
        let mut actions = json!({});
        for a in self.legal() {
            actions[self.slot(a).to_string()] = match a {
                Action::BeginFusion(id) => json!({"type":"begin_fusion","fusion_entity_id":id}),
                Action::PlayMode(k) => {
                    json!({"type":"play_card","hand_index":k,"mode_id":self.programs[&p.hand[k].0].enhancements.range(..=p.mana).next_back().unwrap().1})
                }
                Action::PlayCard(k) => json!({"type":"play_card","hand_index":k}),
                Action::Attack(from, to) => {
                    json!({"type":"attack","attacker_id":from,"target_id":to})
                }
                Action::ActivateAmulet(id) => json!({"type":"activate_amulet","amulet_id":id}),
                Action::Evolve(id) => json!({"type":"evolve","unit_id":id}),
                Action::SuperEvolve(id) => json!({"type":"super_evolve","unit_id":id}),
                Action::EndTurn => json!({"type":"end_turn"}),
                Action::UseExtraPp => json!({"type":"use_extra_pp"}),
                Action::Choose(_) | Action::GravePage(_) => return Err("pending choice".into()),
            };
        }
        let hand = p.hand.iter().map(|&(id,entity)| {
            let c=self.repo.get(id).unwrap();
            let (attack, life) = self.hand_stats(c, entity);
            json!({"card_id":id,"current_cost":self.cost(id,entity),"attack":attack,"life":life,"keywords":c.keywords})
        }).collect::<Vec<_>>();
        let mut request = json!({"view":view,"prior":prior});
        request["position"] = pos;
        request["actions"] = actions;
        request["hand"] = Value::Array(hand);
        Ok(request)
    }
}
