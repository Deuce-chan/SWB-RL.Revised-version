"""Seat-balanced V1 evaluation. Each random opponent owns a separate draw stream."""
import numpy as np


class Matchup:
    def __init__(self, games, offset, seed, opponent):
        self.learner = (np.arange(games) + offset) % 2
        self.opponent = opponent
        self.rng = [np.random.default_rng(seed + offset + j) for j in range(games)]

    def select(self, frame, policy):
        rows = np.flatnonzero((frame["status"] == 0) & (frame["seat"] != self.learner))
        ids = policy.ids.copy()
        if rows.size and self.opponent is not None:
            self.opponent.step(policy.obs, policy.legal, None)
            ids[rows] = self.opponent.ids[rows]
        elif rows.size:
            for j in rows:
                ids[j] = self.rng[j].choice(np.flatnonzero(policy.legal[j]))
        return ids


class Score:
    def __init__(self):
        self.games = np.zeros(2, dtype=int)
        self.wins = np.zeros(2, dtype=int)
        self.truncated = 0

    def record(self, groups, matchups):
        for (_, winners, _), match in zip(groups, matchups, strict=True):
            done = winners < 2
            self.truncated += int((~done).sum())
            self.games += np.bincount(match.learner[done], minlength=2)
            self.wins += np.bincount(match.learner[match.learner == winners], minlength=2)
        n = int(self.games.sum())
        w = int(self.wins.sum())
        return dict(completed=n, truncated=self.truncated, wins=w, losses=n-w,
                    win_rate=w/n if n else None, games_by_seat=self.games.tolist(),
                    wins_by_seat=self.wins.tolist())
