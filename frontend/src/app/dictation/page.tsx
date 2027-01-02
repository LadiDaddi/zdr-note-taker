"use client";

import { useRouter } from 'next/navigation';
import { Settings as Gear } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Dictionary } from '@/components/Dictation/Dictionary';
import { History } from '@/components/Dictation/History';
import { Styles } from '@/components/Dictation/Styles';
import { usePlatform } from '@/hooks/usePlatform';
import { useDictation } from '@/lib/dictation';

const PANEL = 'min-h-0 flex-1 overflow-y-auto pb-6';

export default function Page() {
  const router = useRouter();
  const mac = usePlatform() === 'macos';
  const { status, save } = useDictation();
  return (
    <div className="flex h-screen flex-col bg-gray-50">
      <Tabs defaultValue="history" className="mx-auto flex min-h-0 w-full max-w-3xl flex-1 flex-col p-6 pb-0">
        <div className="mb-4 flex items-center justify-between gap-3">
          <h1 className="text-2xl font-bold text-gray-900">Dictation</h1>
          <Button variant="outline" size="sm" onClick={() => router.push('/settings?tab=dictation')}><Gear className="mr-2 h-4 w-4" />Settings</Button>
        </div>
        {status?.unsupported && <p role="alert" className="mb-3 text-sm text-gray-700">{status.unsupported}</p>}
        <TabsList className="justify-start self-start">
          <TabsTrigger value="history">History</TabsTrigger>
          <TabsTrigger value="style">Style</TabsTrigger>
          <TabsTrigger value="dictionary">Dictionary</TabsTrigger>
        </TabsList>
        {status && (
          <>
            <TabsContent value="history" className={PANEL}><History settings={status.settings} save={save} /></TabsContent>
            <TabsContent value="style" className={PANEL}><Styles settings={status.settings} save={save} wayland={status.wayland} mac={mac} /></TabsContent>
            <TabsContent value="dictionary" className={PANEL}><Dictionary settings={status.settings} save={save} /></TabsContent>
          </>
        )}
      </Tabs>
    </div>
  );
}
