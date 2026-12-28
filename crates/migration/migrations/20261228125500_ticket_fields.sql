-- The description says these three.
ALTER TABLE tickets DROP COLUMN reproduction_steps;
ALTER TABLE tickets DROP COLUMN expected_behavior;
ALTER TABLE tickets DROP COLUMN actual_behavior;
DELETE FROM ticket_field_locks WHERE field IN ('reproduction_steps', 'expected_behavior', 'actual_behavior');
