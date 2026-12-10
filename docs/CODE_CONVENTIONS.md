# The Nine Worlds Codebase Conventions

## Overview

This document establishes coding conventions for The Nine Worlds project, covering Rust, Bevy/ECS, architecture, and quality aspects. These conventions ensure consistency, maintainability, and performance across the codebase.

## Rust Conventions

### Naming

- **Snake Case**: Use snake case for variables, functions, and modules (e.g., `player_stats`, `update_health`).
- **Pascal Case**: Use Pascal case for types and traits (e.g., `PlayerStats`, `HealthUpdate`).
- **Descriptive Names**: Choose descriptive names that clearly convey purpose.

### Module and Crate Organization

- **Logical Grouping**: Group related functionality into modules and crates.
- **Clear Boundaries**: Define clear boundaries between crates, avoiding circular dependencies.
- **Feature Flags**: Use feature flags in `Cargo.toml` to enable/disable optional functionality.

### Visibility

- **Minimize Exposure**: Use `pub` sparingly, preferring `pub(crate)` or private visibility where possible.
- **Public API**: Clearly define the public API for each crate.

### Error Handling

- **Result Type**: Use `Result` for fallible operations, defining custom error types where necessary.
- **Panic Policy**: Avoid panics in normal operation; reserve them for unrecoverable errors.

### Traits and Generics

- **Trait Usage**: Use traits to define shared behavior, avoiding overly complex hierarchies.
- **Generics**: Use generics judiciously to avoid unnecessary complexity.

### Documentation

- **Doc Comments**: Use Rust doc comments (`///`) to document public APIs.
- **Inline Comments**: Use inline comments (`//`) sparingly to clarify complex logic.

### Ownership and Borrowing

- **Minimize Cloning**: Avoid unnecessary cloning and allocations, preferring references where possible.
- **Ownership Clarity**: Ensure ownership and borrowing relationships are clear and idiomatic.

## Bevy/ECS Conventions

### Component Design

- **Single Responsibility**: Design components with a single responsibility.
- **Data-Oriented**: Prefer data-oriented components over behavior-oriented ones.

### System Organization

- **System Sets**: Use Bevy's system sets to organize related systems.
- **Query Efficiency**: Optimize queries by minimizing the number of components accessed.

### Resource Usage

- **Resource Scoping**: Scope resources to the smallest possible scope (e.g., local, system, or global).
- **Resource Initialization**: Initialize resources using `init_resource` or `insert_resource`.

### Events/Messages

- **Event Usage**: Use events for decoupled communication between systems.
- **Event Data**: Keep event data minimal and focused.

### Queries and Commands

- **Query Best Practices**: Use queries efficiently, avoiding unnecessary iterations.
- **Command Buffers**: Use command buffers for deferred entity modifications.

### Entity Relationships

- **Parent-Child**: Use parent-child relationships for hierarchical entities.
- **Entity References**: Avoid direct entity references, preferring component-based communication.

### System Scheduling

- **Scheduling Order**: Define system scheduling order using `add_system` and `add_system_to_stage`.
- **Parallelism**: Leverage Bevy's parallelism where possible.

### ECS vs Ordinary Rust

- **Prefer ECS**: Use ECS for game logic and state management, reserving ordinary Rust structs and methods for utility code.

## Architecture Conventions

### Separation of Concerns

- **Game Logic**: Separate game logic from rendering, UI, physics, and modding.
- **Dependency Boundaries**: Maintain clear dependency boundaries between crates.
- **Public API**: Clearly define the public API for each crate.
- **Avoid Circular Dependencies**: Eliminate circular dependencies between crates.
- **Avoid Premature Abstraction**: Avoid unnecessary abstractions and premature generalization.

## Quality Conventions

### Testing

- **Unit Tests**: Write unit tests for core functionality.
- **Integration Tests**: Write integration tests for system interactions.
- **Test Coverage**: Aim for high test coverage, especially for critical components.

### Logging

- **Logging Levels**: Use appropriate logging levels (e.g., `info!`, `warn!`, `error!`).
- **Contextual Information**: Include contextual information in log messages.

### Error Reporting

- **Descriptive Errors**: Provide descriptive error messages to aid debugging.
- **Error Handling**: Handle errors gracefully, avoiding crashes where possible.

### Performance

- **Performance Profiling**: Regularly profile the codebase to identify performance bottlenecks.
- **Optimization**: Optimize critical paths, avoiding premature optimization.

### Formatting and Linting

- **Rustfmt**: Use `rustfmt` for consistent code formatting.
- **Clippy**: Use `clippy` to enforce coding standards and catch common mistakes.

### Documentation Requirements

- **API Documentation**: Document all public APIs using Rust doc comments.
- **Architectural Documentation**: Maintain high-level architectural documentation for each crate.

## Conclusion

Adhering to these conventions will ensure The Nine Worlds codebase remains maintainable, performant, and scalable as the project grows. Developers are encouraged to follow these guidelines and contribute to their ongoing refinement.