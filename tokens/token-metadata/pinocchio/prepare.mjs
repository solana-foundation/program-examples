import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, renameSync } from 'node:fs';

const metadataProgram = 'metaqbxxUerdq28cj1RbAWkYQm3ybzjb6a8bt518x1s';
const fixture = 'tests/fixtures/token_metadata.so';

// Cache one successful dump for all three examples without changing the user's CLI config.
if (!existsSync(fixture)) {
    mkdirSync('tests/fixtures', { recursive: true });
    execFileSync('solana', ['program', 'dump', '--url', 'mainnet-beta', metadataProgram, fixture + '.tmp'], {
        stdio: 'inherit',
    });
    renameSync(fixture + '.tmp', fixture);
}
