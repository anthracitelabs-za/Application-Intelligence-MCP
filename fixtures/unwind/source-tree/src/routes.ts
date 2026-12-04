// Route fixture: Unwind must report the endpoint as a candidate item.
import { compress } from "./compress";

export function registerRoutes(app: { post: (path: string, handler: unknown) => void }) {
  app.post("/compress", async (request: { input: string }) => {
    return compress(request.input);
  });
}
