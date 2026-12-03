"""Spec T, D7: an old id after a rename means its entry, everywhere ids are read."""

from locus.heuris import registry


def test_an_alias_is_its_entry():
    assert registry.canonical("gr-ai-ml") == "out-of-bits"
    assert registry.canonical("out-of-bits") == "out-of-bits"
    assert registry.canonical("nothing-like-it") == "nothing-like-it"
    assert registry.area_of("gr-ai-ml") == "Projects"
