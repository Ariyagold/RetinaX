# RBAC Quick Reference

## Role to Base Permissions (get_base_permissions)

| Role | Level | Base Permissions |
|------|-------|------------------|
| Admin | 5 | SystemAdmin, ManageUsers, ManageAccess, WriteRecord, ReadAnyRecord |
| Ophthalmologist | 4 | ManageUsers, ManageAccess, WriteRecord, ReadAnyRecord |
| Optometrist | 3 | ManageUsers, ManageAccess, WriteRecord, ReadAnyRecord |
| Staff | 2 | ManageUsers |
| Patient | 1 | None (implicit own-record access outside RBAC) |
| None | 0 | None |

## Permission to Roles (defaults)

| Permission | Default Roles |
|------------|---------------|
| ReadAnyRecord | Admin, Ophthalmologist, Optometrist |
| WriteRecord | Admin, Ophthalmologist, Optometrist |
| ManageAccess | Admin, Ophthalmologist, Optometrist |
| ManageUsers | Admin, Ophthalmologist, Optometrist, Staff |
| SystemAdmin | Admin |

## Role hierarchy (inheritance)

- Admin can configure a parent role: `set_role_parent(caller, role, parent)`.
- A role inherits its parent's base permissions (transitively).
- Explicit revokes (`custom_revokes`) override inherited grants.
- Cycles and excessive hierarchy depth are rejected.
- `clear_role_parent(caller, role)` removes the inheritance link.

## Notes

- This table reflects only base permissions from `get_base_permissions`.
- Custom grants/revokes, ACL groups, and delegations are evaluated separately.
- Inherited base permissions apply in addition to the role's own base permissions.
