# Nexus

**A Rust-based peer orchestrator for interoperable, distributed AI
systems.**

Nexus is an independent orchestration service written in Rust. It
exposes native capabilities through the [Model Context Protocol
(MCP)](https://modelcontextprotocol.io/) and can discover and invoke
capabilities exposed by another MCP-compatible orchestrator.

Nexus is being developed alongside **Orbit**, a Python-based
orchestrator. Together, they explore a polyglot, peer-to-peer
architecture in which independently implemented systems can collaborate
through a shared capability interface.

> **Project status:** Experimental prototype. Bidirectional capability
> discovery and cross-system invocation have been demonstrated locally.
> A complete multi-step collaborative workflow, production security,
> resilience, and deployment hardening remain future work.

------------------------------------------------------------------------

## Project at a glance

  Component          Implementation                 Local endpoint
  ------------------ ------------------------------ -----------------------------
  Nexus              Rust, Tokio, Axum              `http://127.0.0.1:8100/mcp`
  Orbit              Python, FastAPI, LangGraph     `http://127.0.0.1:8000/mcp`
  Interoperability   Model Context Protocol (MCP)   HTTP

Nexus is not simply a collection of tools hosted for Orbit. It has its
own runtime, MCP endpoint, native capability implementations, and
peer-discovery logic. Orbit has its own independent orchestration stack
and capabilities.

The systems are designed as **peers**, not as a permanent master and
worker.

## Architecture

``` text
                 MCP / HTTP
       capability discovery and invocation
       <------------------------------->
  +-------------------+          +-------------------+
  |       ORBIT       |          |       NEXUS       |
  |                   |          |                   |
  | Python            |          | Rust              |
  | FastAPI           |          | Axum              |
  | LangGraph         |          | Tokio             |
  |                   |          |                   |
  | LLM and app       |          | Native Rust       |
  | integrations      |          | capabilities      |
  |                   |          |                   |
  | Port 8000         |          | Port 8100         |
  +-------------------+          +-------------------+
```

### How peer discovery works

1.  Each system exposes its capabilities through an MCP endpoint.
2.  Nexus can query Orbit's MCP endpoint and discover Orbit's tools.
3.  Orbit can query Nexus's MCP endpoint and discover Nexus's tools.
4.  Each side can invoke a discovered remote capability through MCP.
5.  The receiving system executes the capability using its own
    implementation and returns the result.

The current integration uses naming prefixes to distinguish remote
capabilities:

-   Orbit registers Nexus capabilities with the `nexus.` prefix, for
    example `nexus.text.analyze`.
-   Nexus exposes discovered Orbit capabilities with the `orbit__`
    prefix, for example `orbit__llm.write`.

The prefixes also help prevent a system from re-importing capabilities
that originated from itself through the peer.

## Native Nexus capabilities

Nexus currently exposes these native tools:

  -----------------------------------------------------------------------
  Capability                          Purpose
  ----------------------------------- -----------------------------------
  `text.analyze`                      Returns basic text statistics,
                                      including character, word, and line
                                      counts.

  `json.pretty`                       Formats JSON into a readable
                                      representation.

  `system.info`                       Returns system information.
  -----------------------------------------------------------------------

The exact input and output schemas are advertised through MCP tool
discovery.

## Orbit: the other peer

Orbit is the Python-based counterpart to Nexus. It uses FastAPI for its
service interface and LangGraph for workflow orchestration. It provides
LLM-related functionality and application integrations, including email
and calendar capabilities.

Orbit exposes its capabilities through MCP, allowing Nexus to discover
and invoke them without needing to know their internal Python
implementation.

The goal is interoperability between two independently implemented
orchestrators---not to make Nexus dependent on Orbit, or Orbit dependent
on Nexus.

## Demonstrated functionality

The following has been tested locally:

-   Both services run independently on their own ports.
-   Nexus's MCP endpoint returns its three native capabilities and
    discovered Orbit capabilities.
-   Orbit's federation refresh successfully registered three Nexus
    capabilities.
-   Orbit's capability registry showed `nexus.text.analyze`,
    `nexus.json.pretty`, and `nexus.system.info`.
-   Orbit successfully invoked `nexus.text.analyze` through its MCP
    endpoint.
-   Nexus successfully invoked Orbit's `orbit__llm.write` capability and
    received a generated response.

### Example: Orbit invokes Nexus

A text-analysis request was sent to Orbit's MCP endpoint. Orbit routed
the call to Nexus, which executed its native `text.analyze` capability
and returned structured results.

Example input:

``` text
Orbit and Nexus are collaborating. Each orchestrator contributes its own capabilities.
```

Observed result:

``` json
{
  "result": {
    "characters": 86,
    "lines": 1,
    "words": 11
  }
}
```

The response was returned with `isError: false`.

This demonstrates remote capability invocation. It does **not** by
itself mean the full chained workflow---where Orbit passes the returned
analysis to its LLM and produces a synthesized answer---is complete.
That is a planned next step.

## Running Nexus locally

### Prerequisites

-   Rust toolchain installed (including Cargo).
-   Orbit running if you want Nexus to discover and invoke Orbit
    capabilities.
-   Local ports `8100` (Nexus) and `8000` (Orbit) available.

### Start Nexus (PowerShell)

From the Nexus project directory:

``` powershell
Set-Location "C:\dev\nexus"

# Tell Nexus where Orbit's MCP endpoint is.
$env:ORBIT_MCP_URL = "http://127.0.0.1:8000/mcp"

cargo run
```

Nexus should start on:

``` text
http://127.0.0.1:8100
```

Its MCP endpoint is:

``` text
http://127.0.0.1:8100/mcp
```

### Start Orbit

In a separate PowerShell window, start Orbit from its own project
directory. Its peer URL should point to Nexus:

``` powershell
$env:NEXUS_MCP_URL = "http://127.0.0.1:8100/mcp"
```

Then launch Orbit using its own project instructions.

**Startup order:** Start Nexus first, then Orbit. This allows Orbit to
discover Nexus as it starts. If the peer starts later, use the
federation refresh mechanism exposed by Orbit to retry discovery.

> The commands above reflect the current local development setup. Check
> the source configuration if you change ports, endpoint paths, or
> environment-variable names.

## Testing the Nexus MCP endpoint

The following PowerShell request checks that Nexus responds to an MCP
`tools/list` request:

``` powershell
$body = '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'

$result = Invoke-RestMethod `
    -Uri "http://127.0.0.1:8100/mcp" `
    -Method Post `
    -ContentType "application/json" `
    -Body $body

$result.result.tools | Select-Object name
```

Expected native capabilities include:

``` text
text.analyze
json.pretty
system.info
```

When Orbit is available and peer discovery is configured, the returned
list can also include tools with the `orbit__` prefix.

## Presentation-ready overview

Nexus is part of an experimental peer-to-peer AI orchestration
architecture built around two independent systems: Orbit, implemented in
Python using FastAPI and LangGraph, and Nexus, implemented in Rust using
Tokio and Axum.

The objective is to explore how independently developed
orchestrators---potentially built with different languages and
frameworks---can discover and use each other's capabilities without
being tightly coupled.

Both systems expose their capabilities through the Model Context
Protocol (MCP). This gives each orchestrator a standardized way to
discover remote tools, understand their input schemas, and invoke them.

A key design decision is that Orbit and Nexus operate as peers rather
than following a permanent master-worker relationship. Each has its own
runtime and native capabilities, and each can expose functionality for
the other to use.

So far, bidirectional capability discovery has been implemented and
tested. Orbit can discover Nexus's native Rust capabilities, including
text analysis, JSON formatting, and system information. Nexus can
discover Orbit's capabilities, including its LLM-writing functionality.
Cross-system invocation has also been demonstrated in both directions.

The next step is to build multi-step collaborative workflows in which
one orchestrator delegates part of a task to its peer, receives the
result, and incorporates that result into its own reasoning and
execution.

The broader aim is to explore interoperable, polyglot, distributed AI
orchestration: multiple independent systems contributing their own
capabilities to solve a shared task.

## Roadmap

-   [x] Implement an independent Rust-based MCP service.
-   [x] Expose native Nexus capabilities.
-   [x] Discover Orbit capabilities from Nexus.
-   [x] Discover Nexus capabilities from Orbit.
-   [x] Invoke a Nexus capability through Orbit.
-   [x] Invoke an Orbit capability through Nexus.
-   [ ] Build a complete multi-step collaborative workflow.
-   [ ] Add clearer execution traces and activity-stream visibility.
-   [ ] Improve timeout handling, retries, and failure recovery.
-   [ ] Define stronger authentication and authorization between peers.
-   [ ] Add integration tests and production deployment configuration.

## Design principles

-   **Peer-to-peer:** Neither orchestrator is inherently the permanent
    controller of the other.
-   **Loose coupling:** Peers interact through advertised capability
    interfaces rather than internal implementation details.
-   **Polyglot by design:** Each system can use the language and runtime
    best suited to its responsibilities.
-   **Capability-oriented:** Systems expose specific tools rather than
    sharing their entire internal codebase.
-   **Incremental collaboration:** Remote invocation is the foundation;
    richer multi-step workflows can be layered on top.

## Current limitations

This is a local experimental prototype, not a production-ready
distributed platform. The current demonstrations establish MCP discovery
and invocation, but further work is needed for robust workflow
coordination, authentication, authorization, observability, retries,
lifecycle management, and deployment.

------------------------------------------------------------------------

**In short:** Nexus is a Rust-based peer orchestrator that communicates
with Orbit through MCP. Together, they demonstrate how independent AI
orchestration systems built with different technology stacks can
discover and invoke each other's capabilities.
