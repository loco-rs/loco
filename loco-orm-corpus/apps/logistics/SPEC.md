# Logistics corpus app (KPI 16 round, D1038)
Locations, legs (directed graph with one cycle), shipments (status, optimistic lock, soft delete),
polymorphic events. Steps L01..L10 cover recursive CTEs (UNION ALL and UNION), stale writes,
numeric ranges, bulk status update with read-back, soft delete, morph, unique-with-deleted, insert_many returning.
