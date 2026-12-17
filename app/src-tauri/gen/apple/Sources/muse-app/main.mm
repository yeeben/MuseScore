#include "bindings/bindings.h"
#import <AVFoundation/AVFoundation.h>

int main(int argc, char * argv[]) {
	// Muse is an instrument: its sound plays even with the ringer switch set to silent, as
	// music apps do, and mixes with other apps' sound rather than stopping it.
	[[AVAudioSession sharedInstance] setCategory:AVAudioSessionCategoryPlayback
	                                  withOptions:AVAudioSessionCategoryOptionMixWithOthers
	                                        error:nil];
	ffi::start_app();
	return 0;
}
