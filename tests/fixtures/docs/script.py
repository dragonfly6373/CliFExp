#!/usr/bin/env python3
"""A Python fixture for the code renderer (T053): docstrings, decorators, f-strings, classes."""

from dataclasses import dataclass


@dataclass
class Entry:
    name: str
    size: int = 0

    def human_size(self) -> str:
        for unit in ("B", "KB", "MB", "GB"):
            if self.size < 1024:
                return f"{self.size:.0f} {unit}"
            self.size /= 1024
        return f"{self.size:.1f} TB"


if __name__ == "__main__":
    # A comment with unicode: café, 日本語
    print([Entry("a.txt", 2048).human_size()])
