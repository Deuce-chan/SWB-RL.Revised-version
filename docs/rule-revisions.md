# Rotation rules and worked examples

[日本語](rule-revisions.ja.md) · [English](rule-revisions.md) · [README](../README.md)

This guide records the rulings used by the revised simulator, including corrections made during testing. It is an unofficial implementation reference. The numbers next to Japanese card names are database IDs.

## 1. Opening hands and public information

The 516-card snapshot includes Basic, sets 5–10 and a single exception, ストームブラスト (10131320). The [set list](../data/rotation_packs.json) and [exception](../swb/db/repository.py) are separate. The exception applies when set 10 is enabled.

- Mulligan replacements are drawn before the returned cards are shuffled back. With 40 distinct singletons, none of the four returned cards can come back during the redraw. The next normal draw can find one.

- By default the policy sees the opposing hand size but not its contents or the opposing decklist. Fusion reveals the host and material count. Material identities stay private after the host enters play.

- Discard counts are visible. Discarded identities remain private. Opponent counts by card track destroyed followers and amulets. The full opposing graveyard breakdown is hidden. Internal diagnostic logs can contain private information.

## 2. Playing cards, choosing targets and activating amulets

- Followers and amulets can enter play without a valid Fanfare target. Amulets can also activate without a target. A spell requiring a manual target needs a legal one. Random or area effects alone do not require a populated enemy board.

- A spell leaves the hand on play. With only 赤色流し (10642310) and 旧き天刀・ヴォーラライ (10644120), only the latter can be discarded. 顎門の別れ (10942310) needs two other cards.

- With an empty hand, 波揺花・ユウベ still grants the maximum PP increase and crest on evolution, バベロンシティ can still activate for 1 PP, and 地害の兎 evolves even when there is no card to banish.

- 探偵のルーペ (10001210) locks its target, removes Ward and destroys itself. Activation reactions such as 歌劇の助手 follow. If the rabbit dies at that point, the target is never selected again.

- 海蝕の三叉槍 (10763210) deals 2 on activation, destroys itself, then allows 翼天の変貌・オルメリオ to react. With no target the amulet still destroys itself. Its 4-damage Fanfare can likewise miss. The fourth destruction restarts the cycle at step 1.

## 3. Spells, shadows and Necromancy

**Resolve the entire spell → put it in the graveyard → process waiting Last Words.** A destroyed follower contributes its shadow at destruction.

- 夜の唱のライブ (10753310) distributes 6 damage before checking Necromancy 6. Starting at 5 shadows gives no leader damage and ends at 6. Starting at 6 deals 2 to the opposing leader and ends at 1.

- Destroying ドゥームズチェンジ・グレモリー (11054120) at 1 shadow brings the count to 2, then spends both to draw one. At 0, 魂の捕食 (10052310) destroys her for one shadow, draws two and supplies the second shadow when it finishes. Last Words spends both to draw one more. Total drawn is three, with zero shadows left.

## 4. Entry effects and trigger order

Entry effects can trigger on reanimation or when an effect puts a card into play from deck or hand. Ordinary Fanfare requires playing the card. Entries and destruction take effect immediately. Other triggered abilities normally wait for the current sequence to finish.

- When 生命蒔く異形 (11014120) draws 不殺の団結者 (10313110) then 発芽の組員 (10911110), both enter before the first copy appears. The second follower gets no Fanfare. A card drawn into a full board stays in hand.

- With the crest from 不殺の継承者・クルル, 水鏡の信頼 summons two different followers and buffs the board by +1/+1 before each newcomer gets −1/−1. Two 1/1 followers both survive.

- Exception for 侮蔑の継承者・アジュラフリート (10344110) on its controller’s turn. Each wave it survives after taking damage deals 1 to the opposing leader before the next wave. Dying on the third wave gives 2 total, surviving all three gives 3.

## 5. Start of turn, crests and Faith

- Identical crests do not stack. Start-of-turn effects such as 鳥獣の述懐, 不毛の証言 and 地害の三悪・ラピッドハット fire before removal even on the final 1→0 tick. ディメンションストレンジャー also counts down without fusion.

- Extending the crest from 千金の大参謀・アルメリゼ repeats the sword and cup sequence. If step 1 of ノインハウエルの尋問 has no target, the next activation still heals 2 at step 2.

- The healing reaction of the crest from 焦灰のアナテマ・バーンドナイト applies once on its holder’s turn. Healing 2 from 撃針の看守 on the other player’s turn causes no 1-damage penalty.

- Mode 3 of アルビオンバハムート banishes both sides’ crests and preserves Faith and its value. If the summon from 天晶の深淵 raises Faith from 6 to 7, X + Y + Z uses 7.

- With at least six evolutions, 新約・白の章 and four copies of 奏絶の顕現・リーシェナ, the white chapter breaks and 天司長の後継・サンダルフォン invokes into its slot. Last Words heals 1 but has no space for the black chapter. The crest is granted, Sandalphon returns to hand, then the normal draw occurs. With three copies there is room for the black chapter.

## 6. Evidence and specific conditions

- Evidence amulets enter with one stack and require a free slot, including when summoned by effects. The old amulet is banished and its stacks transfer. Three becomes four. The 1 PP activation draws one and spends one stack, once per turn per instance. A replacement can activate again. Zero stacks destroys it.

- 理想郷・ニーゲルヘリア heals 2 when banished during transfer, but not on destruction. 神殺現場 puts 神域の物証 on the enemy board if there is space even without a follower to banish.

- 最凶の収容 is playable with one stack. It preserves that stack and destroys nothing. With at least two, it spends two even on an empty opposing board. Without Evidence in hand, 蒐集の発露 deals its random 4 damage without the extra draw, and 天喰の強奪犯 grants no maximum PP.

- 万術の咎人・セフィー can fuse at 0 or 1 PP without spending PP or summoning. Enhance 6 on 苛烈の参謀 restores 3 PP and adds 勇烈の兵士 to hand. 気高き黒翼・オリヴィエ restores only 1 SEP when starting at 1 because the cap is 2.

- Playing 操嵩のアナテマ・ダストデイズ first gives a total combo count of 2 even against an empty board. 渇命の破壊者 does not evolve without another eligible ally. 人滅の三悪・ランペイジ rounds halved maximum health up (19→10).

## 7. Victory and provisional rulings

If both leaders reach zero simultaneously, **the non-active player wins**. With both at 1, the attack effect of キュートな悪魔・リリム ends the game before combat.

**Provisional.** For set 9 Dragon checks on whether a leader was attacked on the previous allied turn, an attacker destroyed after declaration but before combat does not count. Client confirmation is pending.

## 8. Questions about copies and zone changes

These revised rulings describe the intended behavior. The published engine may not yet implement all of them.

**Q. Does a copy made by 天踏む《吊るされた男》・ローフラッド (10514110) keep the buff from the crest of 操嵩のアナテマ・ダストデイズ (10714110)?**

Yes. A copy inherits the effects on the selected instance. A printed 2/2 buffed to 4/4 enters your hand as a 4/4 on either evolution. Super-evolution also reduces its cost by 1. The original stays unchanged in the opposing deck. Creating a new card with the same name is a separate operation.

**Q. What if a buffed 天司長の後継・サンダルフォン (10404110) is invoked and returns to hand?**

It enters the field with the buff. Returning from the field to hand resets its attack and defense to their original values.

**Q. Does オーバーディメンション (10134310) preserve Spellboost counts when shuffling the hand back into the deck?**

Yes. Each card keeps its own count. If a card with seven boosts is redrawn by the effect, the five explicit boosts bring it to twelve. The normal boost for playing the spell brings it to thirteen. Cards still in the deck receive neither increase. Granted Rush, Storm and stat bonuses also survive a later redraw unless they expire.

**Q. Does 天司長の後継・サンダルフォン retain its Super Skybound Art progress through the Fanfare or super-evolution effect of 奥夜花・シャクドウ (10554120)?**

Bonus progress for 奥義 and 解放奥義 is an exception. Treat both redraws of one ability as a single resolution. The same card returned on the first redraw and drawn on the second keeps its progress if it finishes in hand. Even if drawn on the first redraw, it loses the bonus if it finishes in the deck. A later ability cannot restore it. A different copy with the same name does not inherit the bonus.

## Verification

[Instructions](../README.md#quick-start) · [Fusion](../tests/test_fusion_privacy.py) · [Discards](../tests/test_discard_privacy.py) · [Timing](../tests/test_spell_necromancy_timing.py) · [Evidence](../tests/test_evidence.py) · [Simultaneous lethal](../tests/test_simultaneous_lethal.py) · [Set 9](../tests/test_rotation09.py) · [Set 10](../tests/test_rotation10.py)
