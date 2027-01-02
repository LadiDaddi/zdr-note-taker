import React from 'react';
import { Keyboard, Lock, Users, ShieldCheck, Cpu } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { OnboardingContainer } from '../OnboardingContainer';
import { useOnboarding } from '@/contexts/OnboardingContext';

export function WelcomeStep() {
  const { goNext } = useOnboarding();

  const features = [
    {
      icon: Keyboard,
      title: 'Hold right Alt (right Command on a Mac), speak, and let go to type with your voice',
    },
    {
      icon: Lock,
      title: 'Audio is never saved. Meetings are encrypted and stay on this computer',
    },
    {
      icon: Users,
      title: 'Labels who is speaking as Speaker 1, Speaker 2 and so on. Markdown copies are optional, in Settings > General',
    },
    {
      icon: ShieldCheck,
      title: 'In meetings, removes personal information it detects before text is shown or saved. It can miss some, so review notes before sharing',
    },
    {
      icon: Cpu,
      title: 'Works offline after the model download. No cloud AI',
    },
  ];

  return (
    <OnboardingContainer
      title="Welcome to ZDR Note Taker"
      description="Dictate into any app and transcribe meetings, without keeping the audio."
      step={1}
      hideProgress={true}
    >
      <div className="flex flex-col items-center space-y-10">
        {/* Divider */}
        <div className="w-16 h-px bg-gray-300" />

        {/* Features Card */}
        <div className="w-full max-w-md bg-white rounded-lg border border-gray-200 shadow-sm p-6 space-y-4">
          {features.map((feature, index) => {
            const Icon = feature.icon;
            return (
              <div key={index} className="flex items-start gap-3">
                <div className="flex-shrink-0 mt-0.5">
                  <div className="w-5 h-5 rounded-full bg-gray-100 flex items-center justify-center">
                    <Icon className="w-3 h-3 text-gray-700" />
                  </div>
                </div>
                <p className="text-sm text-gray-700 leading-relaxed">{feature.title}</p>
              </div>
            );
          })}
        </div>

        {/* CTA Section */}
        <div className="w-full max-w-xs space-y-3">
          <Button
            onClick={goNext}
            className="w-full h-11 bg-gray-900 hover:bg-gray-800 text-white"
          >
            Get Started
          </Button>
          <p className="text-xs text-center text-gray-500">Downloads about 1.4 GB once</p>
        </div>
      </div>
    </OnboardingContainer>
  );
}
