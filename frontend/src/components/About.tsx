import React, { useState, useEffect } from "react";
import { getVersion } from '@tauri-apps/api/app';
import Image from 'next/image';


export function About() {
    const [currentVersion, setCurrentVersion] = useState<string>('0.5.1');

    useEffect(() => {
        // Get current version on mount
        getVersion().then(setCurrentVersion).catch(console.error);
    }, []);

    return (
        <div className="p-4 space-y-4 h-[80vh] overflow-y-auto">
            {/* Compact Header */}
            <div className="text-center">
                <div className="mb-3">
                    <Image
                        src="icon_128x128.png"
                        alt="ZDR Note Taker logo"
                        width={64}
                        height={64}
                        className="mx-auto"
                    />
                </div>
                <span className="text-sm text-gray-500"> v{currentVersion}</span>
                <p className="text-medium text-gray-600 mt-1">
                    Local meeting notes. Audio is never written to disk.
                </p>
            </div>

            {/* Features Grid - Compact */}
            <div className="space-y-3">
                <h2 className="text-base font-semibold text-gray-800">How this build handles your data</h2>
                <div className="grid grid-cols-2 gap-2">
                    <div className="bg-gray-50 rounded p-3 hover:bg-gray-100 transition-colors">
                        <h3 className="font-bold text-sm text-gray-900 mb-1">Audio discarded</h3>
                        <p className="text-xs text-gray-600 leading-relaxed">Audio is transcribed in memory, then dropped. Transcripts and notes stay on this computer until you delete them.</p>
                    </div>
                    <div className="bg-gray-50 rounded p-3 hover:bg-gray-100 transition-colors">
                        <h3 className="font-bold text-sm text-gray-900 mb-1">Speakers labeled</h3>
                        <p className="text-xs text-gray-600 leading-relaxed">Voices are labeled Speaker 1, Speaker 2 and so on. No voiceprint is saved, and labels restart each meeting.</p>
                    </div>
                    <div className="bg-gray-50 rounded p-3 hover:bg-gray-100 transition-colors">
                        <h3 className="font-bold text-sm text-gray-900 mb-1">Personal information removed</h3>
                        <p className="text-xs text-gray-600 leading-relaxed">On by default for meetings. Detected names, numbers and addresses are replaced before text is shown or saved. It can miss some, so review before sharing.</p>
                    </div>
                    <div className="bg-gray-50 rounded p-3 hover:bg-gray-100 transition-colors">
                        <h3 className="font-bold text-sm text-gray-900 mb-1">Works everywhere</h3>
                        <p className="text-xs text-gray-600 leading-relaxed">Google Meet, Zoom, Teams-online or offline.</p>
                    </div>
                </div>
            </div>

            {/* Footer - Compact */}
            <div className="pt-2 border-t border-gray-200 text-center">
                <p className="text-xs text-gray-400">
                    Based on open-source code by Zackriya Solutions (MIT License). Other licenses are in THIRD-PARTY-NOTICES.txt in the app&apos;s folder.
                </p>
            </div>
        </div>

    )
}