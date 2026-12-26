-- throughx invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id throughx.inv01
-- @dialects sqlite,postgres
-- @desc every appointment has a doctor and a patient
SELECT a."id" FROM "appointments" a LEFT JOIN "doctors" d ON d."id" = a."doctor_id" LEFT JOIN "patients" p ON p."id" = a."patient_id" WHERE d."id" IS NULL OR p."id" IS NULL;
