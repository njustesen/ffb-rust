"""The bb2025 stars holding given skills, their eligible teams, and the teams two groups share.

Usage: python -I star_skill_teams.py "Skill A,Skill B" "Skill C"
Each argument is a group of skill names; a star is in a group when it holds one of them. The
last line lists the teams a star of every group is eligible for (empty: no team fields them
together under the eligibility lists).
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "..", "..", "..", "data", "star_players", "bb2025.json")


def skill_names(player):
    out = []
    for s in player.get("position", player).get("skills", []):
        out.append(s["name"] if isinstance(s, dict) else s)
    return out


def main():
    with open(DATA, encoding="utf-8") as f:
        stars = json.load(f)
    if isinstance(stars, dict):
        stars = stars.get("stars", [])
    groups = [[k.strip() for k in a.split(",") if k.strip()] for a in sys.argv[1:]]
    shared = None
    for g in groups:
        teams = set()
        for s in stars:
            names = [n for p in s.get("players", []) for n in skill_names(p)]
            if any(k in names for k in g):
                print(s["id"], sorted(s.get("eligible", [])))
                teams |= set(s.get("eligible", []))
        shared = teams if shared is None else shared & teams
    print("SHARED", sorted(shared or []))


if __name__ == "__main__":
    main()
