# Card bugs fixed in the Rust port

[Back to README](../README.md) · [Rule changes and Q&A](rule-revisions.md) · [日本語版](rust-fixes.ja.md)

These examples describe how cards behave in [Rust revision b0678b0](https://github.com/Deuce-chan/SWB-RL.Revised-version/commit/b0678b0). The project follows the Japanese card text and the rulings agreed on during the port. These rulings are unofficial. Some interactions still play out differently in the original Python engine.

## Attacks, evolution, and granted abilities

| Card | Corrected behavior |
|---|---|
| Anisage, Clear Resolve | Anisage has Storm and can attack through Ward. She no longer starts with Ward herself. |
| Erntz, Governing Justice | Erntz can still attack enemy followers after evolving on the turn she enters play, even though evolving removes Ward. |
| Wamdus, Water Personified | Wamdus no longer starts with Barrier. One Super-Evolve option grants it to other allies. |
| Lu Woh, Light Personified | The ability checks whether the attacker has Storm. It no longer gives Lu Woh Storm. |
| Remi & Rami, Two-Faced Witch | You can select an evolved Golem when super-evolving Remi & Rami. It gets +3/+3 without evolving again. |
| Depths of the Eld Lance | Only unevolved followers are valid targets. |
| Enamored Researcher | Only the Obsessed Test Subject selected on evolution gains Bane. |
| Exella, Nocturnal General | The bonus counts only your other followers. Amulets no longer increase it. |

## Costs, hand, and deck

| Card | Corrected behavior |
|---|---|
| Primate Plotters | Neither Fanfare nor Evolve adds 1 to the cost of the card copied from your opponent’s hand. |
| Heel, My Dearie / Bottomless Gluttony | Each Earth Rite reduces the cost of these cards by 1 while they are in your hand. The discounts persist across turns. |
| Raio, Elimination Manifest / Ersatz Elimination | Each cost reduction stops at 0. If Raio reduces a 2-cost follower to 0, the subsequent increase of 1 from Ersatz Elimination brings its cost to 1. |
| City of Babelon | Activating the amulet now discards the selected card from your hand before increasing Countdown. |
| Imari, Dewdrop | Fanfare draws only a spell. Super-Evolve draws up to two 1-cost spells with different names. |
| Call of the Megalorca | The draw effect can only draw another copy of Call of the Megalorca. |
| Rusty, Luxcard Trickster | Rusty no longer starts with Rush. Super-Evolve draws every copy from your deck, even if there are more than three. Only the copies drawn this way gain Storm. |
| Thestae, Anathema of Distortion / Curiosity Abounds | Followers summoned directly from the deck keep their buffs. A follower with +1/+1 from Thestae’s crest gets another +1/+1 from Curiosity Abounds, for a total of +2/+2. Verified with seed 102. |

## Crystallize, banishment, and effect order

| Card | Corrected behavior |
|---|---|
| Sublime Eld Tome | Destroying your own crystallized follower restores 2 play points because it was an amulet when selected. Verified with seed 382. |
| Reverend of Finance / Rings of Moonlight | Amulet counts include followers in play as crystallized amulets. |
| Alabaster Bahamut | Option 3 banishes both players’ crests without triggering Last Words. |
| Istyndet vs. Mitilykket | The reference to Last Words in the crest’s text no longer gives the card itself Last Words. Last Words granted by other effects still count. |
| Calamity in Custody | The effect below the divider restores 2 defense when you play the card. It no longer triggers on fusion. |
| Detective's Lens | First select the target. The Lens then destroys itself before removing Ward from that target. |

## Verification

All 92,836 frames matched the reference replay across 920 cases covering 392 standard seeds, 76 targeted scenarios, 348 cases from earlier sets, and 104 card interactions. The `--jp` flag in [effect_check.py](../rust/effect_check.py) adjusts the comparison engine to reflect the Japanese card text and the project’s rulings. These tests do not cover every possible combination.

[Card effects and regression tests](../rust/src/opening/battle/effects.rs) · [Triggered abilities](../rust/src/opening/battle/listeners.rs) · [Verification notes in Japanese](../rust/TRANSFERS.md)
