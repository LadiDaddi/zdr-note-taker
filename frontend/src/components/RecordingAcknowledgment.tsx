"use client";

import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { answerWith } from '@/lib/policy';

export function RecordingAcknowledgment() {
  const [open, setOpen] = useState<{ text: string; answer: (yes: boolean) => void } | null>(null);

  useEffect(() => {
    answerWith((text) => new Promise((answer) => setOpen({ text, answer })));
    return () => answerWith(null);
  }, []);

  const finish = (yes: boolean) => {
    open?.answer(yes);
    setOpen(null);
  };

  return (
    <Dialog open={open !== null} onOpenChange={(next) => { if (!next) finish(false); }}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Before you record</DialogTitle>
          <DialogDescription className="whitespace-pre-wrap text-gray-700">{open?.text}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="outline" onClick={() => finish(false)}>Cancel</Button>
          <Button onClick={() => finish(true)}>I confirm, start recording</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
