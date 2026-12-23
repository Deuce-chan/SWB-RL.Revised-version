use super::*;
impl Battle<'_> {
    pub fn local_table(&self) -> Value {
        let human = &self.state.players[0];
        let sides: Vec<_>=(0..2).map(|i|{
            let p=&self.state.players[i];
            let board:Vec<_>=self.boards[i].iter().map(|u|json!({
                "id":u.card_id,"eid":u.entity_id,"a":u.attack,"h":u.health,"amulet":u.amulet,
                "count":u.countdown,"earth":u.earth_sigil_count,"evidence":u.evidence_count,
                "tags":([(u.ward,"守護"),(u.storm,"疾走"),(u.granted_rush,"突進"),(u.drain,"ドレイン"),
                (u.bane,"必殺"),(u.aura,"オーラ"),(u.intimidate,"威圧"),(u.ambush,"潜伏"),
                (u.barrier,"バリア"),(u.super_evolved,"超進化"),(u.evolved&&!u.super_evolved,"進化"),
                (u.silenced,"能力消失")].into_iter().filter_map(|(b,t)|b.then_some(t)).collect::<Vec<_>>())
            })).collect();
            json!({"hp":p.health,"mana":p.mana,"max":p.max_mana,"ep":p.evolution_points,"sep":p.super_evolution_points,
                "epp":p.extra_pp_available,"shadows":p.shadows,"deck":p.deck.len(),"hand":p.hand.len(),
                "board":board,"emblems":self.emblems[i],"faith":self.faiths[i],"turn":p.turns_started,
                "plays":self.played[i],"evos":self.evolutions[i],"destroyed":self.destroyed_followers[i]})
        }).collect();
        let hand:Vec<_>=human.hand.iter().map(|&(id,e)|{
            let (a,h)=self.hand_stats(self.repo.get(id).unwrap(),e);
            json!({"id":id,"eid":e,"cost":self.cost(id,e),"a":a,"h":h,"boost":self.spellboosts.get(&e),
            "bonus":self.burst_bonus.get(&e),"keys":self.hand_keywords.get(&e),"fusion":self.fused.get(&e).map(Vec::len)})
        }).collect();
        let choices: Vec<_> = if self.active() == 0 && self.state.phase == Phase::AwaitingChoice {
            self.queue
                .options
                .iter()
                .skip(self.queue.grave_page.unwrap_or(0) * 16)
                .take(16)
                .map(|&e| {
                    let card = human
                        .graveyard
                        .iter()
                        .chain(human.hand.iter())
                        .find(|h| h.1 == e)
                        .map(|h| h.0);
                    json!({"eid":e,"card":card})
                })
                .collect()
        } else {
            vec![]
        };
        let legal: Vec<_> = if self.active() == 0 && self.winner().is_none() {
            self.legal().into_iter().map(|a| self.slot(a)).collect()
        } else {
            vec![]
        };
        json!({"sides":sides,"hand":hand,"first":self.state.first_player,"phase":self.state.phase,
         "choices":choices,"modes":self.mode_options,"fusion":self.fusion_target.is_some(),"legal":legal,
         "winner":self.winner(),"turn":self.state.turn})
    }
}
