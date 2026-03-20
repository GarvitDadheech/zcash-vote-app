import { Channel, invoke } from "@tauri-apps/api/core";
import { SetElectionMessage } from "./SetElectionMessage";
import { SubmitHandler, useForm } from "react-hook-form";
import { useEffect, useRef, useState } from "react";
import Swal from "sweetalert2";
import { Spinner } from "./Spinner";
import {
  Card,
  CardDescription,
  CardHeader,
  CardTitle,
} from "./components/ui/card";
import {
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from "./components/ui/form";
import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { RadioGroup, RadioGroupItem } from "./components/ui/radio-group";
import { z } from "zod";
import { zodResolver } from "@hookform/resolvers/zod";

const voteSchema = z.object({
  address: z.string().min(1, "A choice is required"),
  amount: z.coerce.number().int(),
});

export const Vote: React.FC<ElectionProps> = ({ election }) => {
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [bulkJson, setBulkJson] = useState<string>("");
  const jobChannelsRef = useRef<Channel<string>[]>([]);

  // JSON payload schema for "Vote All".
  const bulkSchema = z.object({
    votes: z.array(
      z.object({
        address: z.string().min(1, "address is required"),
        amount: z.coerce.number().int().nonnegative(),
      })
    ),
  });

  const form = useForm<z.infer<typeof voteSchema>>({
    resolver: zodResolver(voteSchema),
    defaultValues: {
      address: "",
      amount: 0,
    },
  });
  const { control, handleSubmit } = form;

  useEffect(() => {
    if (election == undefined || election.id == "") return;
    // Initialize the bulk template with all election candidates.
    const template = {
      votes: election.candidates.map((c) => ({
        address: c.address,
        amount: 0,
      })),
    };
    setBulkJson(JSON.stringify(template, null, 2));
  }, [election?.id]);

  const onSubmit: SubmitHandler<Vote> = (vote) => {
    setBusy(true);
    (async () => {
      try {
        const amount = Math.floor(vote.amount * 100000);
        const voteChannel = new Channel<string>();
        voteChannel.onmessage = (m) => setMessage(m);
        jobChannelsRef.current.push(voteChannel);

        const jobId: string = await invoke("enqueue_vote", {
          channel: voteChannel,
          address: vote.address,
          amount,
        });

        setMessage(`[${jobId}] QUEUED`);
      } catch (e) {
        console.log(e);
        await Swal.fire({
          icon: "error",
          title: String(e),
        });
      } finally {
        setBusy(false);
      }
    })();
  };

  const voteAll = async () => {
    setBusy(true);
    (async () => {
      try {
        const payload = bulkSchema.parse(JSON.parse(bulkJson));
        const jobIds = await Promise.all(
          payload.votes.map(async (v) => {
            const amount = Math.floor(v.amount * 100000);
            const voteChannel = new Channel<string>();
            voteChannel.onmessage = (m) => setMessage(m);
            jobChannelsRef.current.push(voteChannel);

            const jobId: string = await invoke("enqueue_vote", {
              channel: voteChannel,
              address: v.address,
              amount,
            });

            return jobId;
          })
        );

        setMessage(`Enqueued ${jobIds.length} vote(s).`);
      } catch (e) {
        await Swal.fire({
          icon: "error",
          title: String(e),
        });
      } finally {
        setBusy(false);
      }
    })();
  };

  if (election == undefined || election.id == "") return <SetElectionMessage />;

  return (
    <div className="flex flex-col justify-center items-center">
      <Card className="w-md p-2">
        <CardHeader>
          <CardTitle>Vote</CardTitle>
          <CardDescription>{election.question}</CardDescription>
        </CardHeader>
        <Form {...form}>
          <form className="flex bg-gray-100" onSubmit={handleSubmit(onSubmit)}>
            <div className="flex flex-col gap-4">
              <FormField
                control={control}
                name="address"
                render={({ field }) => (
                  <FormItem className="address">
                    <FormLabel>Choose one...</FormLabel>
                    <FormControl>
                      <RadioGroup
                        onValueChange={field.onChange}
                        defaultValue={field.value}
                      >
                        {election.candidates.map((c) => (
                          <FormItem
                            key={c.address}
                            className="flex items-center space-x-3 space-y-0"
                          >
                            <FormControl>
                              <RadioGroupItem
                                value={c.address}
                                id={c.address}
                              />
                            </FormControl>
                            <FormLabel>{c.choice}</FormLabel>
                          </FormItem>
                        ))}
                      </RadioGroup>
                    </FormControl>
                  </FormItem>
                )}
              />

              <FormField
                control={control}
                name="amount"
                render={({ field }) => (
                  <FormItem className="amount">
                    <FormLabel>Votes</FormLabel>
                    <FormControl>
                      <Input
                        id="number"
                        type="number"
                        placeholder="Enter a number"
                        {...field}
                        onChange={(v) => field.onChange(v.target.value)}
                      />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />

              <Button type="submit">Vote</Button>
            </div>
          </form>
        </Form>
      </Card>

      <div className="w-md mt-4 p-2">
        <div className="text-sm font-semibold mb-2">Vote All (JSON Copy/Paste)</div>
        <div className="text-xs text-gray-500 mb-2">
          Paste the JSON below, edit amounts, then click <span className="font-semibold">Vote All</span>.
        </div>
        <textarea
          className="w-full min-h-40 rounded-md border p-2 font-mono text-xs bg-gray-50"
          value={bulkJson}
          onChange={(e) => setBulkJson(e.target.value)}
        />
        <div className="flex gap-3 mt-3">
          <Button
            type="button"
            variant="secondary"
            onClick={() => {
              void navigator.clipboard
                .writeText(bulkJson)
                .then(() => {
                  Swal.fire({
                    icon: "success",
                    title: "Template copied",
                  });
                })
                .catch(async (e) => {
                  await Swal.fire({
                    icon: "error",
                    title: String(e),
                  });
                });
            }}
          >
            Copy template
          </Button>
          <Button type="button" onClick={voteAll} disabled={busy}>
            Vote All
          </Button>
        </div>
      </div>

      {message && !busy && (
        <div className="w-md mt-2 text-xs text-gray-600 break-all">{message}</div>
      )}

      {busy && (
        <div className="fixed inset-0 bg-black/50 flex items-center justify-center z-50">
          <div>{message}&nbsp;</div>
        <Spinner />
      </div>
    )}
    </div>
  );
};
