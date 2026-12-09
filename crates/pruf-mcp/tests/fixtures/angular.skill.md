---
name: angular-component
description: Generate Angular components, services and modules with the Angular CLI. Use when the user asks to create Angular components.
version: 0.5.0
triggers:
  - angular
  - component
  - ng generate
tools:
  - Read
  - Write
  - Bash
---

# Angular Component Generator

Generate Angular components with best practices baked in. Creates the component class, template, styles, and spec file following your project's conventions.

## Usage

```
/angular-component UserProfile
```

This generates:

- `user-profile.component.ts`
- `user-profile.component.html`
- `user-profile.component.scss`
- `user-profile.component.spec.ts`

## Options

- `--standalone`: Generate a standalone component (default in Angular 17+)
- `--inline-template`: Use inline template instead of a separate HTML file
- `--skip-tests`: Skip generating the spec file

## Example

```
/angular-component Dashboard --standalone
```

Produces a standalone component with `imports` array and no NgModule registration needed.

## Notes

- Detects Angular version from `package.json` and adjusts output accordingly
- Follows existing naming conventions found in the project
- Integrates with the project's existing routing if applicable
