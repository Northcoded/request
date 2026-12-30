-- Independent of the next-air-date cursor. Never rewind a subscription.
ALTER TABLE show_subscriptions ADD COLUMN audit_season INTEGER;
ALTER TABLE show_subscriptions ADD COLUMN audit_at INTEGER NOT NULL DEFAULT 0;
