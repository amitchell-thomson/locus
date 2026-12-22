"""The repos push reads each git repository once: a worktree is not a second history."""

from __future__ import annotations

import subprocess

from locus.heuris import repos_push as R


def _git(*a, cwd):
    subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", *a], cwd=cwd, check=True,
                   capture_output=True)


def test_a_worktree_is_read_once_with_its_repository(tmp_path):
    root = tmp_path / "proj"
    main = root / "core"
    main.mkdir(parents=True)
    _git("init", "-q", cwd=main)
    (main / "a.txt").write_text("a")
    _git("add", "a.txt", cwd=main)
    _git("commit", "-q", "-m", "first", cwd=main)
    _git("worktree", "add", "-q", str(root / "core-state"), cwd=main)
    other = root / "site"
    other.mkdir()
    _git("init", "-q", cwd=other)
    (other / "b.txt").write_text("b")
    _git("add", "b.txt", cwd=other)
    _git("commit", "-q", "-m", "site", cwd=other)

    repos = R.git_repos(root)
    assert [p.name for p in repos] == ["core", "site"]
    assert sum(len(R.commits(g)) for g in repos) == 2
