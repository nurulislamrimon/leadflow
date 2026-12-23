import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { type Answer, type ApiError, api, type Model } from "@/lib/api";

const endings: Record<Answer["stop"], string> = {
  finished: "Finished",
  tool_use: "Asked for a tool",
  max_tokens: "Cut off at the longest answer allowed",
  refused: "The model declined to answer",
  other: "Stopped early",
};

export function TryModel({ model, onClose }: { model: Model; onClose: () => void }) {
  const client = useQueryClient();
  const [prompt, setPrompt] = useState("Say hello in one short sentence.");
  const [text, setText] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const request = useRef<string | null>(null);
  const stop = () => {
    if (request.current) void api.cancelAi(request.current);
  };
  // Closing the dialog must not leave a paid request running.
  useEffect(() => stop, []);

  const send = async () => {
    const id = crypto.randomUUID();
    request.current = id;
    setText("");
    setNotice(null);
    setError(null);
    setRunning(true);
    try {
      const answer = await api.tryModel(id, model.id, prompt, (event) => {
        if (event.type === "text") setText((t) => t + event.text);
        else if (event.type === "retrying") setNotice(`${event.reason} Trying again in ${event.delay_secs} s.`);
        else setNotice(`${event.from} failed, so ${event.to} is answering. ${event.reason}`);
      });
      const { input_tokens, output_tokens } = answer.usage;
      setNotice(`${endings[answer.stop]}. Answered by ${answer.model_name}, ${input_tokens} tokens in, ${output_tokens} out.`);
    } catch (e) {
      setNotice(null);
      setError((e as ApiError).message);
    } finally {
      request.current = null;
      setRunning(false);
      void client.invalidateQueries();
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Try {model.name}</DialogTitle>
          <DialogDescription>Sends one real request, billed by {model.provider_name}.</DialogDescription>
        </DialogHeader>
        <form
          className="space-y-3"
          onSubmit={(e) => {
            e.preventDefault();
            void send();
          }}
        >
          <Label htmlFor="try-prompt">Prompt</Label>
          <Textarea id="try-prompt" rows={3} value={prompt} onChange={(e) => setPrompt(e.target.value)} />
          {running ? (
            <Button type="button" size="sm" variant="outline" onClick={stop}>
              Stop
            </Button>
          ) : (
            <Button type="submit" size="sm" disabled={!prompt.trim()}>
              Send
            </Button>
          )}
        </form>
        {(text || running) && (
          <p aria-label="Answer" className="max-h-60 overflow-y-auto rounded-md border bg-muted/40 p-3 whitespace-pre-wrap">
            {text || "Waiting for the first words"}
          </p>
        )}
        <div role="status" className="text-muted-foreground">
          {notice}
        </div>
        {error && (
          <p role="alert" className="text-destructive">
            {error}
          </p>
        )}
      </DialogContent>
    </Dialog>
  );
}
