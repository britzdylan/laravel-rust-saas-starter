import { Plugin } from '@opencode/plugin';
import { AREAS, checkTool } from '../../.agents/hooks/guard.mjs';

export default Plugin.define({
    id: 'agent-loop-guard',
    async setup(ctx) {
        await ctx.tool.hook('execute.before', (event) => {
            if (!Object.hasOwn(AREAS, event.agent)) {
                return;
            }

            const root = ctx.location.project?.directory ?? ctx.location.directory;
            const reason = checkTool(event.agent, event.tool, event.input, root);

            if (reason) {
                throw new Error(reason);
            }
        });
    },
});
