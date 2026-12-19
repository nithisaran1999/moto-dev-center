# system-monitoring Specification

## Purpose

Provides read-only, provenance-aware Linux system resource snapshots with measured utilization, configured disk visibility, and explicit handling of unsupported or failed metrics.

## Requirements

### Requirement: System snapshot identity and timing
The collector SHALL return system snapshots containing hostname, OS name/version, uptime, host-or-container provenance, collection timestamp, and resource sampling timestamps. Timing fields SHALL describe the actual sample interval rather than the API request or cache refresh time.

#### Scenario: Completed sample has accurate timing
- **WHEN** a resource sample completes successfully
- **THEN** the snapshot records when sampling started and ended and preserves the existing host identity, uptime, and provenance fields

#### Scenario: Container collection is not host data
- **WHEN** system resources are collected inside a container
- **THEN** the snapshot is marked `container` and is not represented as native host resource data

### Requirement: CPU inventory and utilization
The collector SHALL report CPU model, logical core count, load averages for 1, 5, and 15 minutes, and overall CPU utilization calculated from successive counter samples. Utilization SHALL be bounded from 0 through 100 percent and MUST NOT be inferred from load average.

#### Scenario: CPU counters yield utilization
- **WHEN** two valid CPU counter samples show both busy and total counter increases
- **THEN** CPU utilization equals the busy-counter delta divided by the total-counter delta over that sample interval

#### Scenario: CPU counters do not advance
- **WHEN** successive CPU counters are invalid, regress, or have no positive total delta
- **THEN** CPU utilization is reported unavailable with a reason instead of zero or a fabricated percentage

### Requirement: Memory and swap usage
The collector SHALL report total and available memory, derive used memory from total minus available, and report total, free, and used swap with usage percentages only where their denominators are valid.

#### Scenario: Memory values are consistent
- **WHEN** valid memory and swap counters are available
- **THEN** byte totals and derived used values are internally consistent and percentages use the corresponding total

#### Scenario: Swap is not configured
- **WHEN** total swap is zero
- **THEN** total, free, and used swap remain accurate and swap utilization is reported as not applicable rather than NaN, infinity, or a misleading percentage

### Requirement: Configured mount-point disk usage
The collector SHALL collect total, available, used, and percentage-used disk capacity for each explicitly configured mount point, preserving the configured path and deterministic ordering. Mount-point configuration SHALL accept only absolute paths and remove duplicates.

#### Scenario: Configured mount is readable
- **WHEN** capacity information for a configured mount point is available
- **THEN** the snapshot reports that mount's byte counts and used percentage independently of other mounts

#### Scenario: One mount cannot be read
- **WHEN** one configured mount is missing, inaccessible, or otherwise unsupported
- **THEN** that mount reports unavailable with a reason and other mount results and system metrics remain available

### Requirement: CPU temperature availability
The collector SHALL report CPU temperature in degrees Celsius when a supported sensor yields a plausible reading. It SHALL distinguish unsupported hardware or sensor layouts from readable sensors that temporarily fail.

#### Scenario: Supported temperature sensor exists
- **WHEN** a recognized CPU temperature source returns a valid reading
- **THEN** the snapshot includes the reading, its availability, and the sample timestamp

#### Scenario: Temperature is unsupported or unreadable
- **WHEN** no supported CPU sensor exists or a recognized sensor cannot be read
- **THEN** temperature has an explicit `unsupported` or `unavailable` state and reason with no zero-degree substitute

### Requirement: Independent metric failure handling
A failure in an optional resource source SHALL NOT discard unrelated valid metrics or basic host identity. Every unavailable or unsupported numeric metric SHALL have a null value and a machine-readable availability state, with a safe human-readable reason where useful.

#### Scenario: Resource collection is partially successful
- **WHEN** CPU sampling succeeds but temperature and one disk mount fail
- **THEN** the response retains CPU and other valid metrics while identifying only the failed metrics as unavailable or unsupported

#### Scenario: Required host identity fails
- **WHEN** required hostname, OS, or uptime information cannot be collected
- **THEN** the collector returns a structured collection error without executing a fallback command or inventing identity data

### Requirement: Additive system collector operation
Protocol v1 SHALL support an additive `get_system` method returning only the system snapshot payload for that request. Existing methods, response compatibility, timeouts, and request/response limits SHALL remain intact, and oversized mount inventories SHALL be trimmed deterministically and marked truncated.

#### Scenario: System request succeeds
- **WHEN** a client sends a valid version 1 `get_system` request
- **THEN** the collector returns the matching request id and a system snapshot without project, agent, OpenSpec, or container payloads

#### Scenario: Legacy snapshot behavior is preserved
- **WHEN** an existing client sends `get_snapshot` or decodes an older successful response
- **THEN** the existing basic host snapshot behavior and response compatibility remain unchanged

### Requirement: Deterministic system collection tests
System collection SHALL be tested with fixed local-source fixtures and controlled counter sequences, including valid samples, malformed values, non-advancing counters, unsupported sensors, zero swap, mount failures, and partial availability, without requiring host infrastructure mutation.

#### Scenario: Fixture suite covers metric outcomes
- **WHEN** the system collector tests run
- **THEN** they verify calculated values, sample timing boundaries, availability states, and partial-failure behavior using deterministic inputs
