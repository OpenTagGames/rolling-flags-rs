"""Many games of Rolling flags at once, to train a bot with. Needs numpy and the shared library:

    cargo rustc --release --lib --crate-type cdylib

reset and step have the shape that Gymnasium made usual, for many games at a time. src/train.rs lists what is in a row
of numbers and what the rewards are."""
import ctypes, os, sys
from pathlib import Path
import numpy as np

UP, DOWN, LEFT, RIGHT, ACTION = 1, 2, 4, 8, 16  # add them up to hold several keys
HERE = Path(__file__).resolve().parent.parent


def _library():
    name = {"darwin": "librolling_flags.dylib", "win32": "rolling_flags.dll"}.get(sys.platform, "librolling_flags.so")
    lib = ctypes.CDLL(str(Path(os.environ.get("CARGO_TARGET_DIR", HERE / "target")) / "release" / name))
    size, pointer = ctypes.c_size_t, ctypes.c_void_p
    lib.train_row.restype = size
    lib.train_new.restype, lib.train_new.argtypes = pointer, [ctypes.c_char_p, size, ctypes.c_char_p, size, size, size, size, size]
    lib.train_reset.restype, lib.train_reset.argtypes = None, [pointer, ctypes.c_uint32, pointer]
    lib.train_step.restype, lib.train_step.argtypes = None, [pointer] * 5
    lib.train_free.restype, lib.train_free.argtypes = None, [pointer]
    return lib


class RollingFlags:
    """map: a map without its ending. hold: for how many sixtieths of a second a step holds its keys. threads: 0 for all cores."""

    def __init__(self, map=HERE / "docs/maps/twin-wells", games=256, balls=8, hold=4, threads=0):
        self._many, self._lib = None, _library()
        png, json = Path(f"{map}.png").read_bytes(), Path(f"{map}.json").read_bytes()
        self._many = self._lib.train_new(png, len(png), json, len(json), games, balls, hold, threads)
        if not self._many:
            raise ValueError("this is not a map, or not 1 to 8000 games of 1 to 8 balls")
        self.games, self.balls, self.hold, self.row = games, balls, hold, self._lib.train_row()

    def _rows(self):
        return np.empty((self.games, self.balls, self.row), np.float32)

    def reset(self, seed=None):
        """gives the rows (games, balls, row) and an empty dict"""
        rows = self._rows()
        self._lib.train_reset(self._many, int(np.random.randint(2**31)) if seed is None else seed, rows.ctypes.data)
        return rows, {}

    def step(self, keys):
        """keys: whole numbers (games, balls). Gives rows, rewards (games, balls), over (games), cut short after ten minutes (games), {}.
        The step after a game's end starts a new game, and its keys do not count."""
        keys = np.ascontiguousarray(keys, np.uint8)
        if keys.shape != (self.games, self.balls):
            raise ValueError(f"keys must have the shape {(self.games, self.balls)}")
        rows, rewards, over = self._rows(), np.empty(keys.shape, np.float32), np.empty(self.games, np.uint8)
        self._lib.train_step(self._many, keys.ctypes.data, rows.ctypes.data, rewards.ctypes.data, over.ctypes.data)
        return rows, rewards, over == 1, over == 2, {}

    def close(self):
        if self._many:
            self._lib.train_free(self._many)
        self._many = None

    __del__ = close
