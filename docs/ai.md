# Lotaki for people and agents

Status: draft 7, 30 December 2026. Planning only.

Software used to be the only thing talking to a database. Now agents do too, and they behave differently: they ask many similar questions, try things to see what happens, get column names wrong, and need to be stopped before they do damage. A Berkeley study calls this workload high in volume, repetitive and steerable, and argues databases should be redesigned for it ([Liu et al.](https://arxiv.org/abs/2509.00997)).

Lotaki treats an agent as a user with its own identity, limits and history.

## Finding the right context

```rust
let context = acme.recall("why does pump S-101 keep failing?")
    .from(["asset", "work_order", "manual"])
    .budget(2_000)          // tokens
    .await?;
```

Recall combines words, meaning and relationships, ranks the results, and packs them into the token budget. It returns the text along with a citation for each piece: table, row and version. You can ask it to explain why something was included or left out.

Everything comes from one moment, and access rules and filters apply before ranking. In fabriq the pieces come from separate systems at different points in time, and filters run at the end, so you can ask for 24 results and get fewer.

## Embeddings you don't manage

You mark which fields carry meaning and Lotaki keeps the vectors current. It skips text that hasn't changed, groups calls to the provider, retries, and shows the cost per tenant.

Models get replaced. When you switch, the new vectors are built next to the old ones, searches keep using the old set until the new one is ready, and then it flips. Vectors can be any size, and one table can have several (fabriq is fixed at 768 numbers and one per row).

Only columns you've allowed are ever sent to a provider, and that's checked as the embedding job's own identity, which has access like any other user.

If the provider is down, your writes still succeed. Rows waiting for a vector are found by their words, and `status` says how many are waiting.

## Memory

Agents need to remember things between runs. A memory table is an ordinary table with a ready-made shape: the fact, where it came from, how sure the agent is, when it was true, and what replaced it. A new fact that contradicts an old one marks it as replaced and doesn't erase it, so you can see what an agent believed last Tuesday.

Later, `lotaki-digest` adds layered summaries: one per item, one per topic, one for the whole tenant. Only the parts that changed are rewritten, so an agent can ask "what's different since I last looked?" cheaply.

## Trying things safely

| Tool | What it does |
|---|---|
| Preview | Runs a write and shows what would change, without saving it |
| Branch | A private copy to experiment in. Make a hundred, compare them, keep one |
| Propose | The agent works in a branch and a person sees the difference and approves exactly that. If the branch changes afterwards, it has to be shown again. An agent can't approve |
| Undo a run | Works out how to reverse what one agent run changed, shows you, then does it |

Undo works because the log records who made each change, under which run, and what the values were before. It goes column by column. If a colleague changed the title since and the agent changed the status, the status goes back and the title stays. Embeddings being refreshed don't count as someone's edit.

Some things are left alone and listed for you: columns someone has changed since, rows other people's data now points at, and values that would break a unique rule. It reaches back as far as the log is kept, and it can't call back an email. [design.md](design.md) has the full rules.

## Limits on what an agent may do

An agent that connects from outside acts for a person, so it gets that person's access at most, and usually less. Reading is allowed by the access rules. Writing is off until you allow it, table by table:

```
agent planner:
    read   asset, work_order
    write  work_order where status == "draft"
    limit  200 rows per run, 2 minutes per run
    ask    before delete
```

Under `lotaki dev`, a change that lets an agent do more waits until you confirm it outside the project. Otherwise a coding agent could edit this block and allow itself.

Every read and write by an agent carries its name, the person it's acting for and the run. You can list what it saw as well as what it changed. The list of what it saw holds row keys and versions and not the contents, and it's kept for 30 days after the run ends unless you change that. Limits per run are counted when a write commits, so two writes at the same time can't both slip under them.

## Helpful answers

An empty result is a dead end for an agent, and it will guess again. From phase 3 on, Lotaki answers with a hint when it can:

```
0 rows. No asset has status "actve". Values in use: active, retired.
```

Tables and columns can carry descriptions, and the schema tool returns them with a few example values. Hints obey access rules, so they never mention something the caller can't see, and that includes another customer's own field names.

Agents often send the same question many times. Identical questions running at the same moment are answered once, and results are reused until something they read changes. A search can also be told that "good enough" is fine, and stop early.

## Text that tries to give orders

Stored text can contain instructions aimed at an agent. Lotaki can't fix that alone, but it can lower the risk. Results mark stored content clearly as data. A guard can check or redact text on its way in and out. Agent limits are enforced by the database whatever the agent was told. DTL can only call outside services you've listed. Native plugins are your own trusted code.

## Agents that run inside

Everything above also works for an agent that connects from outside. Lotaki can run agents itself too: started by a person, a schedule or a change in your data, picked up again after a crash, and held to the same limits. [agents.md](agents.md) has that design.

## Connecting

`lotaki-mcp` gives any MCP client tools for reading, searching, recall, previewing, writing and branches, made from your schema and filtered to what that agent may do. The branch tools join them in phase 7. Your own saved queries, actions and procedures become tools too. The same tools are available as plain functions if you don't use MCP. The first of them come early, in the local preview partway through phase 5: reading the schema, asking, previewing and calling functions, all on your own computer. For rules and in the log they count as an agent acting for you. Their login can only read until you allow writing, table by table. A preview is checked against what you may do and saves nothing, so it works before that on queries and transactional `action`s. Previewing a `procedure` (which may call outside services) is refused straight away so a dry run never sends real mail or charges a card; an `action` that still runs in your own program needs approval before a preview once a run has read outside text. Agents with names, and limits for each run, come with phase 6. This stops mistakes. It doesn't stop a coding agent that may edit the function files `dev` runs, or that has your terminal and can use your own key.

`lotaki docs --for-agents` prints a short guide to your own database (tables, relationships, examples) to put in an agent's instructions.

## Models inside queries

A saved function can call a model, to sort tickets by topic for example. It runs in a background job and the answer is stored in a column with the model's name and version. It never runs inside a write, because a slow or failed model call can't be allowed to hold up a commit. Live queries then pick up the answer like any other change.

## How we'll know it works

- A fixed set of questions with known answers scores recall on every release, including whether anything leaked across tenants or access rules.
- Agents are given ten tasks using only the docs and tools. We count first attempts that work, total tries and tokens used, for both Lotaki and fabriq.
- BranchBench, or a version of it, is run for branches.
- A deliberately badly behaved agent tries to delete data, read another tenant and run forever.
