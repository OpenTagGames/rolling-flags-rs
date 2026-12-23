"""Plays random keys and prints how fast that goes, on one core and on all: python3 python/example.py"""
import time
import numpy as np
from rolling_flags import RollingFlags

chance = np.random.default_rng(1)
for threads, name in ((1, "one core"), (0, "all cores")):
    env = RollingFlags(games=256, threads=threads)
    rows, _ = env.reset(seed=1)
    steps = ended = 0
    start = time.perf_counter()
    while (spent := time.perf_counter() - start) < 10:
        rows, rewards, over, cut, _ = env.step(chance.integers(0, 32, (env.games, env.balls)))
        steps += env.games
        ended += over.sum() + cut.sum()
    ticks = steps * env.hold / spent
    print(f"{name}: {steps / spent:,.0f} steps a second of {env.hold} ticks each, {ticks:,.0f} ticks a second, "
          f"{ticks / 60:,.0f} times real time, {ticks / 60 / 360:.1f} games of six minutes a second, {ended} games ended")
    env.close()
