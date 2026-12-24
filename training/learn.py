"""Trains the network that `learn::Learner` plays with.

The Rust program plays the games and this script learns from them. It first
copies the simple greedy player, then improves by playing against itself (PPO).

    python training/learn.py target/release/mechabob OUTPUT_FOLDER [--hours 4]

Needs PyTorch and a graphics card. A stopped run continues where it was, and
SIGTERM stops one after its current step. With --start, a new run begins with the
network of an earlier one, even if cards or inputs were added since.
"""
import argparse, json, random, signal, struct, subprocess, tempfile, time
from pathlib import Path

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

EMBED, UNIT, ONE, TWO, ACTION = 32, 96, 256, 128, 128
SMALL = 1e-9


class Encoder(nn.Module):
    """Cards on their own, then everything together."""

    def __init__(self, z, extra=0):
        super().__init__()
        self.z = z
        self.embed = nn.Embedding(len(z["cards"]) + 1, EMBED)
        nn.init.normal_(self.embed.weight, std=0.1)
        self.card = nn.Linear(EMBED + z["card"], UNIT)
        self.one = nn.Linear(z["zones"] * UNIT + z["place"] + extra, ONE)
        self.two = nn.Linear(ONE, TWO)

    def forward(self, b, extra=None):
        # b.row is padded with the empty card, whose zone columns are all zero.
        h = F.relu(self.card(torch.cat([self.embed(b["row"]), b["card"]], -1)))
        zone = b["card"][..., : self.z["zones"]]
        pools = torch.einsum("bnz,bnu->bzu", zone, h).flatten(1) / self.z["pool"]
        x = [pools, b["place"]] + ([] if extra is None else [extra])
        return h, F.relu(self.two(F.relu(self.one(torch.cat(x, -1)))))


class Player(nn.Module):
    def __init__(self, z):
        super().__init__()
        self.z = z
        self.body = Encoder(z)
        self.state = nn.Linear(TWO, ACTION, bias=False)
        self.action = nn.Linear(z["kinds"] + z["change"] + 2 * UNIT, ACTION)
        self.out = nn.Linear(ACTION, 1)
        with torch.no_grad():
            self.out.weight.mul_(0.1)

    def forward(self, b):
        h, s = self.body(b)
        # Place zero stands for no card.
        h = F.pad(h, (0, 0, 1, 0))
        pick = lambda at: h.gather(1, at[..., None].expand(-1, -1, UNIT))
        kind = F.one_hot(b["kind"], self.z["kinds"]).float()
        x = torch.cat([kind, b["change"], pick(b["from"]), pick(b["to"])], -1)
        y = self.out(F.relu(self.action(x) + self.state(s)[:, None])).squeeze(-1)
        return y.masked_fill(~b["legal"], -1e9)

    def save(self, path):
        t = {"embed.w": self.body.embed.weight[:-1], "embed.b": torch.zeros(1, EMBED)}
        layers = {"card": self.body.card, "one": self.body.one, "two": self.body.two}
        layers |= {"state": self.state, "action": self.action, "out": self.out}
        for name, l in layers.items():
            t[name + ".w"] = l.weight.T
            t[name + ".b"] = torch.zeros(1, l.out_features) if l.bias is None else l.bias[None]
        t = {k: v.detach().cpu().float().contiguous().numpy() for k, v in t.items()}
        head = {"cards": self.z["cards"], "tables": [[k, *v.shape] for k, v in t.items()]}
        head = json.dumps(head).encode()
        part = Path(str(path) + ".part")
        with open(part, "wb") as f:
            f.write(b"BOBNET1\n" + struct.pack("<I", len(head)) + head)
            for v in t.values():
                f.write(v.astype("<f4").tobytes())
        part.replace(path)


class Judge(nn.Module):
    """Expected result. It sees every board, because only training uses it."""

    def __init__(self, z):
        super().__init__()
        self.body = Encoder(z, z["secret"])
        self.out = nn.Linear(TWO, 1)

    def forward(self, b):
        return self.out(self.body(b, b["secret"])[1]).squeeze(-1)


def grow(model, old, cards):
    """Loads a model that knew fewer cards or inputs. New inputs start at zero."""
    z, now = model.body.z, model.state_dict()
    secret = now["body.one.weight"].shape[1] - z["zones"] * UNIT - z["place"]
    # Parts of each input row. Only the one marked None may have grown.
    parts = {
        "body.card.weight": (EMBED, None),
        "body.one.weight": (z["zones"] * UNIT, None, secret),
        "action.weight": (None, z["change"], UNIT, UNIT),
    }
    for name, new in now.items():
        x = old[name].to(new.device)
        if name == "body.embed.weight":
            row = {key: n for n, key in enumerate(cards)}
            for n, key in enumerate(z["cards"]):
                if key in row:
                    new[n] = x[row[key]]
            new[-1] = x[-1]
        elif name in parts:
            known = sum(p or 0 for p in parts[name])
            sizes = lambda w: [w.shape[1] - known if p is None else p for p in parts[name]]
            for to, part in zip(new.split(sizes(new), 1), x.split(sizes(x), 1)):
                assert part.shape[1] <= to.shape[1], f"{name} lost inputs"
                to.zero_()
                to[:, : part.shape[1]] = part
        else:
            new.copy_(x)


def known_cards(path):
    with open(path, "rb") as f:
        f.read(8)
        size = struct.unpack("<I", f.read(4))[0]
        return json.loads(f.read(size))["cards"]


class Tape:
    """One file of games on the graphics card, cut into decisions."""

    def __init__(self, path, z, device):
        raw = np.memmap(path, np.uint8, "r")
        players, n, cards, options = np.frombuffer(raw[:32], "<u8").astype(int)
        at = 32

        def take(kind, *shape):
            nonlocal at
            size = int(np.prod(shape)) * np.dtype(kind).itemsize
            x = np.frombuffer(raw[at : at + size], kind).reshape(shape)
            at += size
            return torch.from_numpy(x.copy()).to(device)

        self.z, self.n = z, int(n)
        self.steps = take("<i2", players).long()
        self.result = take("<f4", players)
        self.cards = take("u1", n).long()
        self.options = take("u1", n).long()
        self.pick = take("u1", n).long()
        self.chance = take("<f4", n)
        self.place = take("<i2", n, z["place"])
        self.secret = take("<i2", n, z["secret"])
        self.row = take("<i2", cards)
        self.card = take("<i2", cards, z["card"])
        self.kind = take("u1", options)
        self.source = take("u1", options)
        self.to = take("u1", options)
        self.change = take("<i2", options, z["change"])
        assert at == raw.size
        self.card0 = self.cards.cumsum(0) - self.cards
        self.option0 = self.options.cumsum(0) - self.options

    def batch(self, ids, options=True):
        real = lambda x: x.float() / self.z["step"]

        def spread(first, count):
            at = torch.arange(int(count.max()), device=ids.device)
            some = at < count[:, None]
            return (first[:, None] + at).where(some, 0), some

        at, some = spread(self.card0[ids], self.cards[ids])
        b = {
            "row": self.row[at].long().where(some, len(self.z["cards"])),
            "card": real(self.card[at]) * some[..., None],
            "place": real(self.place[ids]),
            "secret": real(self.secret[ids]),
        }
        if options:
            at, some = spread(self.option0[ids], self.options[ids])
            b |= {
                "legal": some,
                "kind": self.kind[at].long(),
                "from": self.source[at].long().where(some, 0),
                "to": self.to[at].long().where(some, 0),
                "change": real(self.change[at]),
            }
        return b

    def credit(self, judge, keep):
        """How much better each decision went than expected, and the target."""
        with torch.no_grad():
            ids = torch.arange(self.n, device=self.row.device)
            v = torch.cat([judge(self.batch(i, False)) for i in ids.split(16384)])
        longest = int(self.steps.max())
        first = self.steps.cumsum(0) - self.steps
        at = torch.arange(longest, device=v.device)
        some = at < self.steps[:, None]
        grid = torch.zeros_like(some, dtype=torch.float)
        grid[some] = v
        last = at == self.steps[:, None] - 1
        after = F.pad(grid[:, 1:], (0, 1))
        gap = torch.where(last, self.result[:, None], after) - grid
        out, run = torch.zeros_like(grid), torch.zeros_like(grid[:, 0])
        for t in range(longest - 1, -1, -1):
            run = (gap[:, t] + keep * run * ~last[:, t]) * some[:, t]
            out[:, t] = run
        return out[some], v + out[some], v


class Games:
    """The Rust program, asked for games one batch ahead."""

    def __init__(self, program, folder):
        self.run = subprocess.Popen([program, "engine-learn"], stdin=-1, stdout=-1, text=True)
        self.z = json.loads(self.run.stdout.readline())
        self.folder, self.n = Path(folder), 0

    def ask(self, net, rival, share, rise, vary, games, seed):
        self.n ^= 1
        path = self.folder / f"tape{self.n}"
        self.run.stdin.write("\t".join(map(str, [net, rival, share, rise, vary, games, seed, path])) + "\n")
        self.run.stdin.flush()
        return path

    def wait(self):
        if not self.run.stdout.readline():
            raise SystemExit("The game program stopped")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("program")
    p.add_argument("folder", type=Path)
    p.add_argument("--start", type=Path, help="folder of an earlier run")
    p.add_argument("--hours", type=float, default=1)
    p.add_argument("--games", type=int, default=384)
    p.add_argument("--rate", type=float, default=3e-4)
    p.add_argument("--curious", type=float, default=0.01, help="bonus for trying things")
    p.add_argument("--keep", type=float, default=0.97, help="how far credit reaches back")
    p.add_argument("--share", type=int, default=20, help="percent of games with rivals")
    p.add_argument("--rise", type=int, default=0, help="percent of teams that level by themselves")
    p.add_argument("--vary", type=int, default=0, help="percent of games with more Health and cheaper upgrades")
    p.add_argument("--copy", type=int, default=6, help="batches of greedy games to copy")
    p.add_argument("--memory", type=float, default=0.65, help="share of the card's memory")
    a = p.parse_args()
    a.folder.mkdir(parents=True, exist_ok=True)
    (a.folder / "old").mkdir(exist_ok=True)
    device = "cuda"
    torch.set_float32_matmul_precision("high")
    # A full card does not fail on Windows. It gets extremely slow instead.
    torch.cuda.set_per_process_memory_fraction(a.memory)
    shelf = tempfile.TemporaryDirectory(prefix="mechabob-", dir="/dev/shm")
    games = Games(a.program, shelf.name)
    player, judge = Player(games.z).to(device), Judge(games.z).to(device)
    learn = torch.optim.Adam([*player.parameters(), *judge.parameters()], a.rate, eps=1e-5)
    now, state, step, seed = a.folder / "now.net", a.folder / "state.pt", 0, 10**9
    if state.exists():
        s = torch.load(state, map_location=device, weights_only=True)
        player.load_state_dict(s["player"])
        judge.load_state_dict(s["judge"])
        learn.load_state_dict(s["learn"])
        step, seed = s["step"], s["seed"]
    elif a.start:
        s = torch.load(a.start / "state.pt", map_location=device, weights_only=True)
        cards = known_cards(a.start / "now.net")
        with torch.no_grad():
            grow(player, s["player"], cards)
            grow(judge, s["judge"], cards)
        player.save(a.folder / "old" / "0.net")
    else:
        for n in range(a.copy):
            path = games.ask("greedy", "greedy", 0, 0, 0, 1500, seed)
            games.wait()
            seed += 1500 * 1000003
            t = Tape(path, games.z, device)
            goal = t.result.repeat_interleave(t.steps)
            for ids in torch.randperm(t.n, device=device).split(4096):
                b = t.batch(ids)
                loss = F.cross_entropy(player(b), t.pick[ids])
                miss = F.mse_loss(judge(b), goal[ids])
                learn.zero_grad()
                (loss + 0.5 * miss).backward()
                learn.step()
            right = (player(b).argmax(1) == t.pick[ids]).float().mean()
            print(f"copy {n}: {t.n} decisions, loss {loss:.3f}, same {right:.3f}, judge {miss:.3f}", flush=True)
        player.save(a.folder / "old" / "0.net")
    for g in learn.param_groups:
        g["lr"] = a.rate
    player.save(now)

    def keep():
        s = {"player": player.state_dict(), "judge": judge.state_dict(), "learn": learn.state_dict()}
        part = Path(str(state) + ".part")
        torch.save(s | {"step": step, "seed": seed}, part)
        part.replace(state)

    end, stop = time.time() + a.hours * 3600, []
    signal.signal(signal.SIGTERM, lambda *_: stop.append(True))
    t = b = None
    while time.time() < end and not stop:
        t0 = time.time()
        old = sorted((a.folder / "old").glob("*.net"), key=lambda p: int(p.stem))
        # Recent rivals are more useful, but old tricks must keep failing too.
        rival = random.choice(old[-10:] if random.random() < 0.7 else old)
        rival = "greedy" if random.random() < 0.1 else rival
        path = games.ask(now, rival, a.share, a.rise, a.vary, a.games, seed)
        games.wait()
        seed += a.games * 1000003
        t1 = time.time()
        t = b = None  # Two tapes at once would not fit.
        t = Tape(path, games.z, device)
        gain, goal, v = t.credit(judge, a.keep)
        fit = 1 - (goal - v).var() / goal.var()
        gain = (gain - gain.mean()) / (gain.std() + SMALL)
        stats = []
        for _ in range(3):
            for ids in torch.randperm(t.n, device=device).split(8192):
                if len(ids) < 1024:
                    continue
                b = t.batch(ids)
                odds = player(b).log_softmax(-1)
                new = odds.gather(1, t.pick[ids, None]).squeeze(1)
                ratio = (new - t.chance[ids]).exp()
                g = gain[ids]
                loss = -torch.min(ratio * g, ratio.clamp(0.8, 1.2) * g).mean()
                spread = -(odds.exp() * odds).sum(-1).mean()
                miss = F.mse_loss(judge(b), goal[ids])
                learn.zero_grad()
                (loss - a.curious * spread + 0.5 * miss).backward()
                nn.utils.clip_grad_norm_(player.parameters(), 0.5)
                nn.utils.clip_grad_norm_(judge.parameters(), 0.5)
                learn.step()
                moved = (t.chance[ids] - new).mean()
                stats.append(torch.stack([spread, moved, miss]).detach())
            if stats[-1][1] > 0.03:
                break
        if not torch.isfinite(torch.stack(stats)).all():
            raise SystemExit("Training broke down")
        step += 1
        player.save(now)
        if step % 25 == 0:
            player.save(a.folder / "old" / f"{step}.net")
            keep()
        if step % 5 == 0 or step < 4:
            s = torch.stack(stats).mean(0)
            turns = t.place[:, 0].float().max() / games.z["step"] * 10
            print(
                f"{step}: {t.n} decisions, games {t1 - t0:.1f}s, learning {time.time() - t1:.1f}s, "
                f"spread {s[0]:.3f}, moved {s[1]:.4f}, judge {s[2]:.3f}, fit {fit:.2f}, "
                f"result {t.result.mean():+.3f}, last turn {turns:.0f}",
                flush=True,
            )
    keep()


main()
