"""Exercise seven set 10 rotation decks through the actual RL environment."""
import random
from pathlib import Path

from scripts.rl_mixed_match import choose_action
from swb.db.repository import CardRepository
from swb.deck_import import audit_official_deck, encode_card_id, parse_official_deck_hash, save_deck_manifest
from swb.engine import ShadowverseEnv, MATCH_SETUP_OFFICIAL
from swb.engine.card_rules import RuleBook
from swb.rl.catalog import TrainableCardCatalog


def main():
    repo = CardRepository("data/cards.sqlite3")
    catalog = TrainableCardCatalog.from_repository(repo)
    book = RuleBook.from_directory("data/rules")
    decks = {}
    for cls in range(1, 8):
        ids = sorted(i for i in catalog.exact_collectible_ids
                     if 11000000 <= i < 11100000 and repo.get(i).class_id in (0, cls))
        assert len(ids) == 16
        ids = ids * 2 + [i for i in ids if repo.get(i).class_id == cls][:8]
        recipe = parse_official_deck_hash(f"1.{cls}." + ".".join(map(encode_card_id, ids)))
        audit = audit_official_deck(recipe, repo)
        assert not audit.issues, audit.issues
        name = f"set10_smoke_{cls}"
        if not Path(f"data/decks/{name}.json").exists():
            save_deck_manifest(audit, name=name, display_name=f"Set 10 validation class {cls}")
        decks[cls] = [catalog.resolve(i) for i in ids]
    for n in range(70):
        a, b = n % 7 + 1, (n + n // 7 + 1) % 7 + 1
        seed = 10000 + n
        rng = random.Random(seed)
        env = ShadowverseEnv(decks[a], decks[b], class_a=a, class_b=b, seed=seed,
                            rulebook=book, card_resolver=catalog.resolve,
                            validate_invariants=True, match_setup=MATCH_SETUP_OFFICIAL)
        env.reset(seed=seed)
        while not (env.terminated or env.truncated):
            env.step(choose_action(env, rng))
        assert not env.truncated, seed
        print(seed, a, b, env.winner, flush=True)


if __name__ == "__main__":
    main()

