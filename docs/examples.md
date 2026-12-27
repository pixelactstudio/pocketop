---
title: Examples
description: Small scripts for pocketop api, to copy and change
---

[`pocketop api`](api.md) is not only for faces. Every example here is complete. Those for the shell need
[`jq`](https://jqlang.org), and run in `bash` or `zsh`.

One line in, the answer out: when the input ends, `pocketop api` waits for the answer and ends too.

## Live numbers

**The processor, for a status bar:**

```sh
echo '{"id":1,"request":{"type":"watch","needs":{"cpu":true}}}' | pocketop api |
  jq -r 'select(.update.cpu) | "CPU \(.update.cpu.usage | round)%"'
```

**The five programs with the most memory:**

```sh
echo '{"id":1,"request":{"type":"watch","needs":{"processes":true}}}' | pocketop api |
  jq -r 'select(.update.processes) | .update.processes.changed | sort_by(-.memory)[:5][]
    | "\(.memory / 1048576 | round) MB\t\(.name)"'
```

**Services that have failed:**

```sh
echo '{"id":1,"request":{"type":"watch","needs":{"services":true}}}' | pocketop api |
  jq -r 'select(.update.services) | .update.services[] | select(.state == "failed") | .name'
```

**What listens on which port:**

```sh
echo '{"id":1,"request":{"type":"watch","needs":{"ports":true}}}' | pocketop api |
  jq -r 'select(.update.ports) | .update.ports[] | [.protocol, .address, .port, .process // "?"] | @tsv'
```

## A stream that goes on

Keep the input open, and a line arrives with every change:

```sh
{ echo '{"id":1,"request":{"type":"watch","needs":{"cpu":true}}}'; cat; } | pocketop api |
  jq --unbuffered -r 'select(.update.cpu) | .update.cpu.usage | round'
```

## The past

These need the [agent](service.md). Times are in milliseconds.

**What used the most processor time in the last 24 hours:**

```sh
now=$(date +%s)000
echo "{\"id\":1,\"request\":{\"type\":\"usage\",\"range\":{\"from\":$((now - 86400000)),\"to\":$now},\"by\":\"app\"}}" |
  pocketop api |
  jq -r 'select(.reply) | .reply.value | sort_by(-.cpuMs)[:5][] | "\(.cpuMs / 60000 | round) min\t\(.name)"'
```

For the network, sort by `-(.downBytes + .upBytes)` instead.

**A day as a table for a spreadsheet,** one row for every five minutes:

```sh
now=$(date +%s)000
echo "{\"id\":1,\"request\":{\"type\":\"history\",\"query\":{\"range\":{\"from\":$((now - 86400000)),\"to\":$now},\"points\":288,\"metrics\":[\"cpu.used_percent\",\"memory.used_percent\"]}}}" |
  pocketop api |
  jq -r 'select(.reply) | .reply.value[] | .metric as $metric | .points[]
    | [(.time / 1000 | floor | todate), $metric, .average, .peak] | @csv' > day.csv
```

## Follow the log of a service

In Node.js, without packages. `node follow.mjs nginx.service`, or without a name for everything:

```js
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";

const api = spawn(process.env.POCKETOP ?? "pocketop", ["api"], { stdio: ["pipe", "pipe", "inherit"] });
let after = Date.now() - 60_000;

function ask() {
  const query = { service: process.argv[2], after, limit: 1000 };
  api.stdin.write(`${JSON.stringify({ id: 1, request: { type: "logs", query } })}\n`);
}

createInterface({ input: api.stdout }).on("line", (line) => {
  const message = JSON.parse(line);
  if (message.type !== "reply") return;
  const { type, value } = message.reply;
  if (type === "failed") throw new Error(value);
  for (const { time, source, message: text } of value) {
    console.log(new Date(time).toLocaleTimeString(), source, text.replace(/\p{Cc}/gu, " "));
    after = time;
  }
  setTimeout(ask, 1000);
});
ask();
```

## Prometheus

`pocketop metrics` prints the current readings once, in the text format of Prometheus, and ends. It
opens no port. To collect them, start node_exporter with
`--collector.textfile.directory=/var/lib/node_exporter/textfile`, so that its
[textfile collector](https://github.com/prometheus/node_exporter#textfile-collector) reads the files
there, and let cron or a timer write one:

```sh
# Every minute, in the crontab of root
* * * * * cd /var/lib/node_exporter/textfile && /usr/local/bin/pocketop metrics > pocketop.tmp && mv pocketop.tmp pocketop.prom
```

Cron does not search `/usr/local/bin`, so write the whole path. A package puts the program in
`/usr/bin`, and an install without the agent in `.local/bin` of your home folder.

The file is written under another name and then moved, so node_exporter never reads half of it.

- The names are those of the [metrics](api.md#the-past) with `pocketop_` in front and `_` for the dot,
  such as `pocketop_disk_used_percent`. The label `name` says which disk, interface, sensor, card,
  fan, battery or core it is.
- A run takes a little over a second. Processor use, rates and how busy a disk is are those of that
  second, not of the whole time since the last run.
- It reads everything itself and does not ask the agent, so it can see what the one who runs it can
  see. The power of the processor needs root.

## When something fails

A reply of the type `failed` has the reason. In a script, look for it:

```sh
echo '{"id":1,"request":{"type":"processDetails","pid":4194303}}' | pocketop api |
  jq -r 'select(.reply.type == "failed") | .reply.value'
```

## Messages instead of scripts

To be told when something happens, you need no script that asks all the time. An [alert rule](alerts.md#rules)
does that, and a [receiver](alerts.md#receivers) of the type `webhook` can call any address of yours.
