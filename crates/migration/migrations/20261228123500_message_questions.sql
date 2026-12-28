-- What the assistant asks with a message, as JSON. NULL: nothing.
ALTER TABLE messages ADD COLUMN questions TEXT;
