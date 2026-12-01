"""한국어기초사전 용언 문형의 원문과 해석 가능한 슬롯."""

from __future__ import annotations

import csv
import json
import re
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

from nikl_import import normalize_text

FRAME_COLUMNS = (
    "lemma", "pos", "source", "source_pos", "entry_id", "sense_id", "status",
    "patterns", "syntactic_annotations", "usage_notes",
)
SLOT = re.compile(r"([1-9][0-9]*)([^\s()/]+(?:/[^\s()/]+)*)")
PARTICLE = re.compile(r"[가-힣]+")
CLAUSE_ENDING = re.compile(r"-[가-힣ㄱ-ㅎᆨ-ᇂ]+")
POS = {"동사": "VV", "형용사": "VA", "보조 동사": "VX", "보조 형용사": "VX"}


@dataclass(frozen=True, slots=True)
class FrameSlot:
    number: int
    markers: tuple[str, ...]
    optional: bool


@dataclass(frozen=True, slots=True)
class FramePattern:
    original: str
    slots: tuple[FrameSlot, ...]
    unresolved: tuple[str, ...]


@dataclass(frozen=True, slots=True)
class SenseFrames:
    lemma: str
    pos: str
    source: str
    source_pos: str
    entry_id: str
    sense_id: str
    status: str
    patterns: tuple[FramePattern, ...]
    syntactic_annotations: tuple[str, ...]
    usage_notes: tuple[str, ...]


def parse_pattern(original: str, lemma: str) -> FramePattern:
    slots = []
    unresolved = []
    tokens = normalize_text(original).split()
    if tokens and tokens[-1] == lemma:
        tokens.pop()
    else:
        unresolved.append("표제어 위치 미확인")
    for token in tokens:
        optional = token.startswith("(") and token.endswith(")")
        match = SLOT.fullmatch(token[1:-1] if optional else token)
        if match is None:
            unresolved.append(token)
            continue
        number, marker = match.groups()
        variants = tuple(marker.split("/"))
        if not all(PARTICLE.fullmatch(value) or CLAUSE_ENDING.fullmatch(value) for value in variants):
            unresolved.append(token)
            continue
        slots.append(FrameSlot(int(number), variants, optional))
    return FramePattern(original, tuple(slots), tuple(unresolved))


def load_frames(resource: Path) -> dict[tuple[str, str], list[SenseFrames]]:
    index = defaultdict(list)
    identities = set()
    with resource.open(encoding="utf-8", newline="") as stream:
        reader = csv.reader(stream, delimiter="\t", strict=True)
        if tuple(next(reader, ())) != FRAME_COLUMNS:
            raise ValueError(f"{resource}: 문형 리소스 헤더가 다릅니다.")
        for row in reader:
            try:
                lemma, pos, source, source_pos, entry_id, sense_id, status, patterns, annotations, usage = row
                identity = (source, entry_id, sense_id)
                if not lemma or POS.get(source_pos) != pos or not all(identity):
                    raise ValueError("표제어, 품사 또는 원천 식별자가 유효하지 않습니다.")
                if identity in identities:
                    raise ValueError(f"뜻풀이 식별자가 중복됩니다. {identity}")
                entry = SenseFrames(
                    lemma, pos, source, source_pos, entry_id, sense_id, status,
                    tuple(parse_pattern(pattern, lemma) for pattern in text_array(patterns)),
                    text_array(annotations), text_array(usage),
                )
            except ValueError as error:
                raise ValueError(f"{resource}:{reader.line_num}: {error}") from error
            identities.add(identity)
            index[(normalize_text(lemma), pos)].append(entry)
    return dict(index)


def text_array(encoded: str) -> tuple[str, ...]:
    values = json.loads(encoded)
    if not isinstance(values, list) or not all(isinstance(value, str) for value in values):
        raise ValueError("문형과 주석 열은 문자열 배열이어야 합니다.")
    return tuple(values)
